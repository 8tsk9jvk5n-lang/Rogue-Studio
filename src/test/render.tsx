import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { App } from "../app/App";
import { AppProvider } from "../app/AppContext";
import { createMemoryBackend, type MemoryBackendOptions } from "./memoryBackend";

export function renderApp(opts?: MemoryBackendOptions) {
  const mem = createMemoryBackend(opts);
  const user = userEvent.setup();
  const utils = render(
    <AppProvider backend={mem.backend}>
      <App />
    </AppProvider>,
  );
  return { ...utils, ...mem, user };
}
