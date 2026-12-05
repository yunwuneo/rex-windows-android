import { Component, type ErrorInfo, type ReactNode } from "react";
import { AlertCircleIcon, RefreshIcon } from "@/design-system/icons";
import { Button } from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";

interface BoardSectionErrorBoundaryProps {
  sectionTitle: string;
  onRetry?: () => void;
  children: ReactNode;
}

interface BoardSectionErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
}

/**
 * Per-section error boundary ensuring a failing board widget never crashes
 * sibling sections on the Home board (Phase 4 UI/UX Spec §3.1).
 */
export class BoardSectionErrorBoundary extends Component<
  BoardSectionErrorBoundaryProps,
  BoardSectionErrorBoundaryState
> {
  state: BoardSectionErrorBoundaryState = {
    hasError: false,
    errorMessage: "",
  };

  static getDerivedStateFromError(
    error: Error,
  ): BoardSectionErrorBoundaryState {
    return {
      hasError: true,
      errorMessage: error?.message || "Render error",
    };
  }

  componentDidCatch(_error: Error, _info: ErrorInfo) {
    // Isolated to this section; no uncaught propagation.
  }

  private handleReset = () => {
    this.setState({ hasError: false, errorMessage: "" });
    this.props.onRetry?.();
  };

  render() {
    if (this.state.hasError) {
      const locale = useAppStore.getState().locale;
      const t = dictionaries[locale];
      return (
        <div
          role="alert"
          data-testid="board-section-error-boundary"
          className="rex-page-pad"
        >
          <div className="flex min-h-[120px] items-center justify-between gap-4 rounded-card border border-line bg-surface px-5 py-4">
            <div className="flex min-w-0 items-center gap-3">
              <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-danger-soft text-danger">
                <AlertCircleIcon size={18} />
              </span>
              <div className="min-w-0">
                <div className="truncate text-[14px] font-semibold text-fg">
                  {this.props.sectionTitle}
                </div>
                <div className="mt-0.5 truncate text-[12px] text-fg-muted">
                  {this.state.errorMessage || t.home.sectionError}
                </div>
              </div>
            </div>
            <Button
              variant="secondary"
              size="sm"
              leftIcon={<RefreshIcon size={14} />}
              onClick={this.handleReset}
            >
              {t.common.retry}
            </Button>
          </div>
        </div>
      );
    }

    return this.props.children;
  }
}
