import { QueryClient } from "@tanstack/react-query";

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      gcTime: 10 * 60_000,
      retry: (failureCount, error) => {
        if (failureCount >= 2) return false;
        if (error && typeof error === "object" && "retryable" in error) {
          return Boolean((error as { retryable?: boolean }).retryable);
        }
        return false;
      },
      refetchOnWindowFocus: false,
      structuralSharing: true,
    },
    mutations: {
      retry: false,
    },
  },
});
