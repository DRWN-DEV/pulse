import React from "react";
import { AlertTriangle, RotateCcw } from "lucide-react";

interface ErrorBoundaryProps {
  children: React.ReactNode;
  resetKey?: string | number;
  label?: string;
}

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
}

export class ErrorBoundary extends React.Component<ErrorBoundaryProps, ErrorBoundaryState> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = { hasError: false, errorMessage: "" };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      errorMessage: error?.message || String(error) || "Unexpected render error",
    };
  }

  componentDidUpdate(prevProps: ErrorBoundaryProps) {
    if (this.state.hasError && prevProps.resetKey !== this.props.resetKey) {
      this.setState({ hasError: false, errorMessage: "" });
    }
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error(`[Pulse ErrorBoundary:${this.props.label ?? "view"}]`, error, info.componentStack);
  }

  render() {
    if (this.state.hasError) {
      return (
        <div
          className="h-full w-full flex flex-col items-center justify-center p-8 text-center gap-4"
          style={{ backgroundColor: "var(--bg-canvas)", color: "var(--text-primary)" }}
        >
          <div
            className="w-12 h-12 rounded-2xl border flex items-center justify-center"
            style={{
              backgroundColor: "rgba(244, 63, 94, 0.12)",
              borderColor: "rgba(244, 63, 94, 0.35)",
            }}
          >
            <AlertTriangle className="w-6 h-6 text-rose-400" />
          </div>
          <div className="space-y-1 max-w-md">
            <h2 className="text-sm font-semibold">
              {this.props.label ? `${this.props.label} encountered an issue` : "View recovery needed"}
            </h2>
            <p className="text-xs font-mono break-words opacity-70">{this.state.errorMessage}</p>
          </div>
          <button
            onClick={() => this.setState({ hasError: false, errorMessage: "" })}
            className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer hover:brightness-110"
            style={{ backgroundColor: "var(--accent)" }}
          >
            <RotateCcw className="w-3.5 h-3.5" />
            Recover View
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}
