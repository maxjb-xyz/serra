import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { applyAccent, loadAccent, loadBackgroundDensity, saveBackgroundDensity } from "./theme/accent";
import "./theme/index.css";

applyAccent(loadAccent());
saveBackgroundDensity(loadBackgroundDensity());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
