// Small pictures of models for lists, drawn when a row asks for one. One
// hidden canvas draws them one after the other, the newest request first, so
// a long list that is scrolled past costs nothing.
import { invoke } from "@tauri-apps/api/core";
import { startWork } from "./modelEdit";
import { ModelRenderer, clipMatrix, fit, type Listed, type ModelData } from "./modelView";

const SIZE = 96;
const KEEP = 800;

type Request = { arc: number; model: Listed; version: number; key: string; done: (picture: string) => void };
const pictures = new Map<string, string>();
let waiting: Request[] = [];
let running = false;
let renderer: ModelRenderer | null = null;
let canvas: HTMLCanvasElement | null = null;

async function draw({ arc, model, version }: Request): Promise<string> {
  const data = await invoke<ModelData>("model_open", { arc, index: model.index, at: model.at });
  if (!renderer) {
    canvas = document.createElement("canvas");
    canvas.width = canvas.height = SIZE;
    renderer = new ModelRenderer(canvas);
  }
  const work = startWork(data);
  const camera = fit(data, work, 0.5, 0.4, 1);
  if (!camera) return "";
  await renderer.open(data, version);
  renderer.build(work);
  renderer.draw(clipMatrix(camera, 1), { fills: [], points: [], picked: [], lines: [] });
  return canvas!.toDataURL();
}

async function run() {
  if (running) return;
  running = true;
  for (let next = waiting.pop(); next; next = waiting.pop()) {
    let picture = pictures.get(next.key);
    if (picture === undefined) {
      picture = await draw(next).catch(() => "");
      pictures.set(next.key, picture);
      if (pictures.size > KEEP) pictures.delete(pictures.keys().next().value!);
    }
    next.done(picture);
  }
  running = false;
}

/// Asks for the picture of a model. Returns how to stop asking.
export function modelPicture(arc: number, model: Listed, version: number, done: (picture: string) => void): () => void {
  const key = `${arc}/${model.index}/${model.at}/${model.stamp}`;
  const known = pictures.get(key);
  if (known !== undefined) {
    done(known);
    return () => {};
  }
  const request = { arc, model, version, key, done };
  waiting.push(request);
  void run();
  return () => (waiting = waiting.filter((r) => r !== request));
}
