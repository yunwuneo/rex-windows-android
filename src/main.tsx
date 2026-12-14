import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/design-system/tokens.css";
import { App } from "@/app/App";
import { installGlobalErrorReporting } from "@/lib/observability";

installGlobalErrorReporting();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
