import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { createRoot } from "react-dom/client";
import { Workspace } from "./Workspace";
import "./style.css";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(<Workspace quick={getCurrentWebviewWindow().label === "quick-paste"} />);
}
