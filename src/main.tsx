import React from "react";
import ReactDOM from "react-dom/client";
import editorWorker from "monaco-editor/esm/vs/editor/editor.worker?worker";
import App from "./App";
import "./index.css";

// Configure Monaco worker locally so the IDE works 100% offline with strict CSP
(self as unknown as { MonacoEnvironment: { getWorker: () => Worker } }).MonacoEnvironment = {
  getWorker() {
    return new editorWorker();
  },
};

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
