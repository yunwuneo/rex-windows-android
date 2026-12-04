import { create } from "zustand";

export type ToastTone = "info" | "success" | "warning" | "danger" | "ticket";

export interface ToastItem {
  id: string;
  message: string;
  tone: ToastTone;
  durationMs: number;
  syncing?: boolean;
  actionLabel?: string;
  onAction?: () => void;
  onExpire?: () => void;
}

interface ToastState {
  toasts: ToastItem[];
  push: (
    toast: Omit<ToastItem, "id" | "durationMs" | "tone"> & {
      tone?: ToastTone;
      durationMs?: number;
    },
  ) => string;
  update: (id: string, patch: Partial<ToastItem>) => void;
  dismiss: (id: string, runExpire?: boolean) => void;
  flushAllPending: () => void;
}

let toastSeq = 1;

export const useToastStore = create<ToastState>((set, get) => ({
  toasts: [],

  push: (input) => {
    const id = `toast-${toastSeq++}`;
    const durationMs =
      input.durationMs ?? (input.actionLabel ? 4000 : 3000);
    const item: ToastItem = {
      id,
      tone: input.tone ?? "info",
      durationMs,
      message: input.message,
      syncing: input.syncing,
      actionLabel: input.actionLabel,
      onAction: input.onAction,
      onExpire: input.onExpire,
    };
    set((state) => {
      const next = [...state.toasts, item];
      // Max 3 stacked toasts; expire oldest if exceeded
      if (next.length > 3) {
        const dropped = next.shift();
        if (dropped?.onExpire) {
          dropped.onExpire();
        }
      }
      return { toasts: next };
    });
    return id;
  },

  update: (id, patch) => {
    set((state) => ({
      toasts: state.toasts.map((t) => (t.id === id ? { ...t, ...patch } : t)),
    }));
  },

  dismiss: (id, runExpire = false) => {
    const target = get().toasts.find((t) => t.id === id);
    set((state) => ({
      toasts: state.toasts.filter((t) => t.id !== id),
    }));
    if (runExpire && target?.onExpire) {
      target.onExpire();
    }
  },

  flushAllPending: () => {
    const list = get().toasts;
    set({ toasts: [] });
    for (const item of list) {
      if (item.onExpire) {
        item.onExpire();
      }
    }
  },
}));
