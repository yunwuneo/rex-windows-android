import { useEffect, useRef } from "react";
import {
  AlertCircleIcon,
  AlertTriangleIcon,
  CheckCircleFillIcon,
  SpinnerIcon,
  TicketMiniIcon,
} from "@/design-system/icons";
import { useToastStore, type ToastItem } from "@/stores/toastStore";

function ToastRow({ toast }: { toast: ToastItem }) {
  const dismiss = useToastStore((s) => s.dismiss);
  const remainingRef = useRef(toast.durationMs);
  const startedAtRef = useRef(Date.now());
  const timerRef = useRef<number | null>(null);

  const startTimer = () => {
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    startedAtRef.current = Date.now();
    timerRef.current = window.setTimeout(() => {
      dismiss(toast.id, true);
    }, remainingRef.current);
  };

  const pauseTimer = () => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
      const elapsed = Date.now() - startedAtRef.current;
      remainingRef.current = Math.max(400, remainingRef.current - elapsed);
    }
  };

  useEffect(() => {
    startTimer();
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [toast.id]);

  const icon = toast.syncing ? (
    <SpinnerIcon size={16} className="text-accent" />
  ) : toast.tone === "success" ? (
    <CheckCircleFillIcon size={16} className="text-success" />
  ) : toast.tone === "warning" ? (
    <AlertTriangleIcon size={16} className="text-warning" />
  ) : toast.tone === "danger" ? (
    <AlertCircleIcon size={16} className="text-danger" />
  ) : toast.tone === "ticket" ? (
    <TicketMiniIcon size={16} className="text-accent" />
  ) : null;

  return (
    <div
      onMouseEnter={pauseTimer}
      onMouseLeave={startTimer}
      className="rex-glass rex-popover-in pointer-events-auto flex min-h-[44px] max-w-[480px] items-center justify-between gap-3 rounded-card px-4 py-2 text-[14px] text-fg"
    >
      <div className="flex min-w-0 items-center gap-2.5">
        {icon && <span className="shrink-0">{icon}</span>}
        <span className="truncate">{toast.message}</span>
      </div>
      {toast.actionLabel && toast.onAction && (
        <button
          type="button"
          onClick={() => {
            const cb = toast.onAction;
            dismiss(toast.id, false);
            cb?.();
          }}
          className="shrink-0 cursor-pointer rounded-control px-2 py-1 text-[13px] font-semibold text-accent hover:bg-accent-soft"
        >
          {toast.actionLabel}
        </button>
      )}
    </div>
  );
}

export function ToastContainer() {
  const toasts = useToastStore((s) => s.toasts);

  if (toasts.length === 0) return null;

  return (
    <div
      aria-live="polite"
      className="pointer-events-none fixed bottom-6 left-1/2 z-[70] flex -translate-x-1/2 flex-col items-center gap-2"
    >
      {toasts.map((toast) => (
        <ToastRow key={toast.id} toast={toast} />
      ))}
    </div>
  );
}
