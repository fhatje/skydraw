import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { PromptBarApp } from "./PromptBarApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <PromptBarApp />
  </StrictMode>
);
