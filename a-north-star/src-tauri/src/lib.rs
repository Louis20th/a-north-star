use core::f64;
use geo::{Distance, Haversine};
use ordered_float::OrderedFloat;
use reqwest;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
    u64,
};
use urlencoding::encode;

// Used to get the neighbouring OSM way node of the point
async fn get_closest_way_node(point: WayPoint) -> Option<Node> {
    let client = reqwest::Client::new();

    let query = build_request_body(QLRequestType::NearestNode { point });
    println!("{}", query);
    let query_encoded = encode(&query);

    let res = client
        .post("https://overpass-api.de/api/interpreter")
        .body(format!("data={}", query_encoded))
        .send()
        .await;

    let data: Option<ResponseElements>;

    match res {
        Ok(res_data) => {
            let txt = res_data.text().await.unwrap();
            let json: Result<Option<ResponseElements>, serde_json::Error> =
                serde_json::from_str(txt.as_str());
            if json.is_ok() {
                data = Some(serde_json::from_str(txt.as_str()).unwrap());
            } else {
                data = None;
            }
        }
        Err(..) => {
            data = None;
        }
    }

    if data.is_some() {
        let nodes: Vec<Node> = data
            .unwrap()
            .elements
            .into_iter()
            .filter_map(|e| {
                if let Element::Node(n) = e {
                    Some(n)
                } else {
                    None
                }
            })
            .collect();

        let mut closest_node = nodes[0].clone();
        let mut dist_to_nearest = Haversine.distance(
            geo::Point::new(closest_node.lon, closest_node.lat),
            geo::Point::new(point.lng, point.lat),
        );
        for n in nodes {
            let dist_to_current = Haversine.distance(
                geo::Point::new(point.lng, point.lat),
                geo::Point::new(n.lon, n.lat),
            );
            if dist_to_current < dist_to_nearest {
                closest_node = n;
                dist_to_nearest = dist_to_current;
            }
        }
        Some(closest_node)
    } else {
        None
    }
}

// Used to get all ways inside bbox and recusivelly their nodes
async fn get_boxed_geodata(bbox: &String) -> Option<Vec<Element>> {
    let client = reqwest::Client::new();
    let query = build_request_body(QLRequestType::BoundData {
        bbox: bbox.to_string(),
    });
    println!("{}", query);
    let query_encoded = encode(&query);
    let res = client
        .post("https://overpass-api.de/api/interpreter")
        .body(format!("data={}", query_encoded))
        .send()
        .await;

    match res {
        Ok(response) => {
            println!("Got response for boxed data");
            let txt = response.text().await.unwrap();
            let all_data: Result<Option<ResponseElements>, serde_json::Error> =
                serde_json::from_str(txt.as_str());
            if all_data.is_ok() {
                Some(all_data.unwrap().unwrap().elements)
            } else {
                None
            }
        }
        Err(..) => None,
    }
}

// calculates haversine distance (in meters from start to end)
fn get_h(start: &Node, end: &Node) -> f64 {
    Haversine.distance(
        geo::Point::new(start.lon, start.lat),
        geo::Point::new(end.lon, end.lat),
    )
}

#[tauri::command(rename_all = "snake_case")]
async fn get_route(request_data: PathRequest) -> Result<PathResponse, String> {
    let starting_node = get_closest_way_node(request_data.start_marker.clone()).await;
    let target_node = get_closest_way_node(request_data.end_marker.clone()).await;
    let geo_data = get_boxed_geodata(&request_data.bounding_box).await;

    match geo_data {
        Some(data) => {
            println!("handling data");

            if starting_node.is_none() {
                println!("no start node");
                let res = build_response(vec![], SearchStatus::BadStartPoint);
                return Ok(res);
            }
            if target_node.is_none() {
                println!("no end node");
                let res = build_response(vec![], SearchStatus::BadEndPoint);
                return Ok(res);
            }

            println!("Got start and end nodes");

            let mut graph = Graph::new(data);
            let path = graph.a_star_search(starting_node.unwrap().id, target_node.unwrap().id);
            if path.is_none() {
                let res = build_response(vec![], SearchStatus::PathNotFound);
                return Ok(res);
            }
            let res = build_response(path.unwrap(), SearchStatus::Success);

            return Ok(res);
        }
        None => Err(String::from("Something went wrong")),
    }
}

fn build_response(path: Vec<WayPoint>, status: SearchStatus) -> PathResponse {
    PathResponse { path, status }
}

fn build_request_body(ql_req_type: QLRequestType) -> String {
    match ql_req_type {
        QLRequestType::NearestNode { point } => {
            format!(
                "[out:json]
                [timeout: 15]
                ;
                (
                    way
                    [\"highway\"!=\"footway\"]
                    [\"highway\"!=\"steps\"]
                    [\"highway\"!=\"path\"]
                    [\"highway\"!=\"pedestrian\"]
                    [\"highway\"!=\"service\"]
                    [\"highway\"!=\"cycleway\"]
                    [\"highway\"]
                    (around:150,{},{});
                        
                );
                out;
                >>;
                out skel;
                ",
                point.lat, point.lng
            )
        }
        QLRequestType::BoundData { bbox } => {
            format!(
                "[bbox:{}]
                [out:json]
                [timeout: 15]
                ;
                (
                    way
                    [\"highway\"!=\"footway\"]
                    [\"highway\"!=\"steps\"]
                    [\"highway\"!=\"path\"]
                    [\"highway\"!=\"pedestrian\"]
                    [\"highway\"!=\"service\"]
                    [\"highway\"!=\"cycleway\"]
                    [\"highway\"];
                        
                );
                out;
                >>;
                out skel;
                ",
                bbox
            )
        }
    }
}

struct Graph {
    // INFO: unfortunate name, this is a map of all Node elements
    // While searching ways member will be used to identify graph nodes
    nodes_map: HashMap<NodeId, Node>,
    ways_map: HashMap<WayId, Way>,
}

impl Graph {
    pub fn new(elements: Vec<Element>) -> Self {
        let mut nodes_m: HashMap<u64, Node> = HashMap::new();
        let mut ways_m: HashMap<u64, Way> = HashMap::new();

        for element in elements {
            match element {
                Element::Node(node) => {
                    nodes_m
                        .entry(node.id)
                        .and_modify(|n| {
                            n.lat = node.lat;
                            n.lon = node.lon;
                        })
                        .or_insert(node.clone());
                }
                Element::Way(way) => {
                    ways_m.entry(way.id).or_insert(way.clone());
                    let is_oneway = way.tags.contains_key("oneway") && way.tags["oneway"] == "yes";
                    let nodes = way.nodes.clone();
                    for i in 0..nodes.len() {
                        let mut rel = if i + 1 < nodes.len() {
                            vec![nodes[i + 1]]
                        } else {
                            vec![]
                        };
                        if !is_oneway && i > 0 {
                            rel.push(nodes[i - 1]);
                        }
                        nodes_m
                            .entry(nodes[i])
                            .and_modify(|n| {
                                n.belongs_to.push(way.id);
                                n.relates_to.append(&mut rel);
                            })
                            .or_insert(Node {
                                id: nodes[i],
                                lat: 0.0,
                                lon: 0.0,
                                belongs_to: vec![way.id],
                                relates_to: rel,
                            });
                    }
                }
            }
        }
        Graph {
            nodes_map: nodes_m,
            ways_map: ways_m,
        }
    }

    fn get_neighbours(&self, node: &Node) -> Vec<NodeId> {
        self.nodes_map.get(&node.id).unwrap().relates_to.clone()
    }

    fn a_star_search(&mut self, start: NodeId, end: NodeId) -> Option<Vec<WayPoint>> {
        // Setup
        let end_node = self.nodes_map.get(&end).unwrap();
        let mut open_nodes = MinHeap::new();
        let mut predecesor_nodes: HashMap<u64, u64> = HashMap::new();
        let mut g_scores: HashMap<u64, f64> = HashMap::new();
        let mut f_scores: HashMap<u64, f64> = HashMap::new();

        g_scores.insert(start, 0.0);
        open_nodes.push((0.0, start));

        // Main loop
        while !open_nodes.is_empty() {
            let (_score, id) = open_nodes.pop();

            // Target node found
            if id == end {
                return Some(self.reconstruct_path(end, &predecesor_nodes));
            }

            let curr_node = self.nodes_map.get(&id).unwrap();
            let nei_adj: HashSet<u64> = self.get_neighbours(curr_node).iter().cloned().collect();

            // Expand the neighbouring nodes
            for neighbour in nei_adj.iter() {
                let neigh_id = neighbour;
                let neigh_score = get_h(
                    self.nodes_map.get(&id).unwrap(),
                    self.nodes_map.get(&neigh_id).unwrap(),
                );
                let temp_score = *g_scores.entry(id).or_insert(f64::MAX) + neigh_score;

                if temp_score < *g_scores.entry(*neigh_id).or_insert(f64::MAX) {
                    predecesor_nodes
                        .entry(*neigh_id)
                        .and_modify(|id_old| *id_old = id)
                        .or_insert(id);
                    g_scores
                        .entry(*neigh_id)
                        .and_modify(|score| *score = temp_score)
                        .or_insert(temp_score);
                    let neigh_node = self.nodes_map.get(neigh_id).unwrap();
                    let f_score = temp_score + get_h(neigh_node, end_node);
                    f_scores
                        .entry(*neigh_id)
                        .and_modify(|score| *score = f_score)
                        .or_insert(f_score);

                    if !open_nodes.contains_node(*neigh_id) {
                        open_nodes.push((f_score, *neigh_id));
                    }
                }
            }
        }

        return None;
    }

    fn reconstruct_path(
        &self,
        end: NodeId,
        predecesors: &HashMap<NodeId, NodeId>,
    ) -> Vec<WayPoint> {
        let end_node = self.nodes_map.get(&end);
        let mut work_path = vec![WayPoint::from_node(end_node)];
        let mut parent = predecesors.get(&end);
        let mut total_distance = get_h(
            end_node.expect(""),
            self.nodes_map.get(parent.expect("")).expect(""),
        );
        while let Some(previous) = parent {
            let prev_node = self.nodes_map.get(previous);
            work_path.push(WayPoint::from_node(prev_node));
            parent = predecesors.get(previous);
            if let Some(parent_id) = parent {
                total_distance = total_distance
                    + get_h(
                        prev_node.expect(""),
                        self.nodes_map.get(parent_id).expect(""),
                    );
            }
        }

        println!("Total path distance: {} m", total_distance);
        return work_path.into_iter().rev().collect();
    }
}

struct MinHeap {
    contains: HashSet<u64>,
    heap: BinaryHeap<Reverse<(OrderedFloat<f64>, u64)>>,
}

impl MinHeap {
    pub fn new() -> MinHeap {
        MinHeap {
            contains: HashSet::new(),
            heap: BinaryHeap::new(),
        }
    }

    pub fn push(&mut self, entry: (f64, NodeId)) {
        self.contains.insert(entry.1);
        self.heap.push(Reverse((OrderedFloat(entry.0), entry.1)));
    }

    pub fn pop(&mut self) -> (OrderedFloat<f64>, u64) {
        let top = self.heap.pop();
        let id = top.unwrap().0 .1;
        self.contains.remove(&id);

        return top.unwrap().0;
    }

    pub fn contains_node(&mut self, id: u64) -> bool {
        self.contains.contains(&id)
    }

    pub fn is_empty(&mut self) -> bool {
        self.contains.is_empty()
    }
}

#[derive(Debug, Deserialize)]
struct PathRequest {
    start_marker: WayPoint,
    end_marker: WayPoint,
    bounding_box: String,
}

#[derive(Debug, Deserialize, Serialize)]
enum SearchStatus {
    GeneralError,
    PathNotFound,
    BadStartPoint,
    BadEndPoint,
    Success,
}

#[derive(Debug, Serialize)]
struct PathResponse {
    status: SearchStatus,
    path: Vec<WayPoint>,
}

#[derive(Debug)]
enum QLRequestType {
    NearestNode { point: WayPoint },
    BoundData { bbox: String },
}

#[derive(Debug, Deserialize)]
struct OsmInfo {
    _timestamp_osm_base: String,
    _copyright: String,
}

#[derive(Debug, Deserialize)]
struct ResponseElements {
    #[serde(skip)]
    _version: f32,
    #[serde(skip)]
    _generator: String,
    #[serde(skip)]
    _osm3s: Option<OsmInfo>,
    elements: Vec<Element>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
enum Element {
    #[serde(rename = "way")]
    Way(Way),
    #[serde(rename = "node")]
    Node(Node),
}

type NodeId = u64;
type WayId = u64;

#[derive(Clone, Debug, Deserialize)]
struct Node {
    id: NodeId,
    lat: f64,
    lon: f64,
    #[serde(default)]
    belongs_to: Vec<WayId>,
    #[serde(default)]
    relates_to: Vec<NodeId>,
}

#[derive(Clone, Debug, Deserialize)]
struct Way {
    id: WayId,
    nodes: Vec<NodeId>,
    #[serde(default)]
    tags: HashMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy)]
struct WayPoint {
    lat: f64,
    lng: f64,
    alt: Option<f64>,
}

impl WayPoint {
    pub fn from_node(n: Option<&Node>) -> WayPoint {
        if let Some(node) = n {
            return WayPoint {
                lat: node.lat,
                lng: node.lon,
                alt: None,
            };
        }
        WayPoint {
            lat: 0.0,
            lng: 0.0,
            alt: None,
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![get_route])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
