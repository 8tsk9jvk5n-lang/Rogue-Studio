import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { AppProvider } from "./app/AppContext";
import { tauriBackend } from "./lib/backend";
import "./index.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <AppProvider backend={tauriBackend}>
      <App />
    </AppProvider>
  </StrictMode>,
);
