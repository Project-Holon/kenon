import { invoke } from "@tauri-apps/api/core";
import { mount } from "svelte";
import App from "./App.svelte";
import "morphe/theme.css";
import "./kenon.css";
import { initTheme, themeStorageKey } from "morphe/theme";
import { installMenuFallback } from "morphe/menu.svelte";

themeStorageKey("kenon.theme");
initTheme();
installMenuFallback();
// The web view asks for permission before a page reads the clipboard; kenon
// reads it itself.
navigator.clipboard.readText = () => invoke<string>("clipboard_text");

const target = document.getElementById("app");
if (!target) throw new Error("no #app element");

export default mount(App, { target });
