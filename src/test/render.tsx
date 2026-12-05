import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import type { ReactElement } from "react";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useSearchStore } from "@/stores/searchStore";
import { useToastStore } from "@/stores/toastStore";

export function resetStores() {
  useAppStore.setState({ ...useAppStore.getInitialState(), locale: "en" }, true);
  useEnvironmentStore.setState(useEnvironmentStore.getInitialState(), true);
  useNavStore.setState(useNavStore.getInitialState(), true);
  useSearchStore.setState(useSearchStore.getInitialState(), true);
  useToastStore.setState(useToastStore.getInitialState(), true);
}

export function renderWithQueries(element: ReactElement) {
  const client = new QueryClient({ defaultOptions: {
    queries: { retry: false, gcTime: Infinity },
  } });
  return {
    ...render(element, { wrapper: ({ children }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ) }),
    client,
  };
}
