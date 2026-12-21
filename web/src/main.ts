import { mount } from "svelte";
import "@fontsource-variable/public-sans";
import App from "./App.svelte";
import "./style.css";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app");
mount(App, { target });
