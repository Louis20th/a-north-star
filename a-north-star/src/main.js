import "./styles.scss";
import * as bootstrap from "bootstrap";
import { Controller } from "./controller";

let controller;

document.addEventListener("DOMContentLoaded", (e) => {
  controller = new Controller("map");

  let map = controller.map;
  map.on("click", (e) => {
    controller.handleClick(e);
  });

  let rstBtn = document.querySelector("#reset");
  rstBtn.addEventListener("click", () => {
    controller.resetView();
  });

  let calcBtn = document.querySelector("#calculate");
  calcBtn.addEventListener("click", () => {
    controller.getRoute();
  });
});
