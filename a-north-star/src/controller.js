const { invoke } = window.__TAURI__.core;

import L, { icon } from "leaflet";
import "leaflet/dist/leaflet.css";
import { resolveResource } from "@tauri-apps/api/path";
import { convertFileSrc } from "@tauri-apps/api/core";

let route;

class Controller {
  constructor(
    mapNode,
    initialView = { coords: [45.80867, 15.9625], zoom: 18 },
  ) {
    this.map = new L.map(mapNode).setView(initialView.coords, initialView.zoom);
    L.tileLayer("https://tile.openstreetmap.org/{z}/{x}/{y}.png", {
      maxZoom: 16,
      attribution:
        '&copy; <a href="http://www.openstreetmap.org/copyright">OpenStreetMap</a>',
    }).addTo(this.map);
    this.markers = new Map();
  }

  getCoordinateField(type) {
    return document.querySelector(`#${type}`);
  }

  updateFields() {
    let out = "";
    if (this.markers.has(Marker.START)) {
      out = coordinateFormater(this.markers.get(Marker.START));
    }
    this.getCoordinateField(Marker.START).value = out;
    out = "";
    if (this.markers.has(Marker.END)) {
      out = coordinateFormater(this.markers.get(Marker.END));
    }
    this.getCoordinateField(Marker.END).value = out;
  }

  async updateMarker(type, coords) {
    let iconPath = await resolveResource("icons/map-marker.svg");
    let markerIcon = L.icon({
      iconUrl: convertFileSrc(iconPath),
      iconSize: [32, 32],
      iconAnchor: [16, 32],
    });
    let marker = L.marker(coords, { icon: markerIcon });
    marker.addTo(this.map);
    this.markers.set(type, marker);
    this.updateFields();
  }

  resetView() {
    if (route != null) {
      this.map.removeLayer(route);
    }
    if (this.markers.size !== 0) {
      this.markers.forEach((marker) => {
        this.map.removeLayer(marker);
      });
      this.markers.clear();
      this.updateFields();
    }
  }

  handleClick(e) {
    if (this.markers.has(Marker.START) && this.markers.has(Marker.END)) {
      this.resetView();
    }
    if (!this.markers.has(Marker.START)) {
      this.updateMarker(Marker.START, e.latlng);
      return;
    }
    if (!this.markers.has(Marker.END)) {
      this.updateMarker(Marker.END, e.latlng);
      return;
    }
  }

  getRoute() {
    if (this.markers.has(Marker.START) && this.markers.has(Marker.END)) {
      let s = this.markers.get(Marker.START).getLatLng();
      let e = this.markers.get(Marker.END).getLatLng();
      let bounds = L.latLngBounds(s, e);
      this.map.flyToBounds(bounds, {
        padding: [50, 50],
      });
      this.map.once("moveend", () => {
        let mapBBox = this.map.getBounds();
        invoke("get_route", {
          request_data: {
            start_marker: { lat: s.lat, lng: s.lng },
            end_marker: { lat: e.lat, lng: e.lng },
            bounding_box: `${mapBBox.getSouth()}, ${mapBBox.getWest()}, ${mapBBox.getNorth()}, ${mapBBox.getEast()}`,
          },
        }).then((res) => (route = drawPath(this.map, res.path)));
      });

      return;
    }
    alert("Please select start and end  point!");
  }
}

function drawPath(map, res) {
  let polyline = [];
  for (let i = 0; i < res.length; ++i) {
    polyline.push([res[i].lat, res[i].lng]);
  }
  let poly = L.polyline(polyline).addTo(map);
  return poly;
}

function coordinateFormater(marker) {
  let out = `${marker.getLatLng().lat.toFixed(5)}, ${marker.getLatLng().lng.toFixed(5)}`;
  return out;
}

const Marker = Object.freeze({
  START: "start",
  END: "end",
});

export { Controller };
