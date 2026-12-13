import { Component, type ErrorInfo, type ReactNode } from "react";

export interface ErrorBoundaryProps {
  children: ReactNode;
  sectionName?: string;
  onReset?: () => void;
}

interface ErrorBoundaryState {
  hasError: boolean;
  error: Error | null;
  componentStack: string | null;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = {
    hasError: false,
    error: null,
    componentStack: null,
  };

  static getDerivedStateFromError(error: Error): Partial<ErrorBoundaryState> {
    return {
      hasError: true,
      error,
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    this.setState({
      componentStack: info.componentStack ?? null,
    });
    console.error("[ErrorBoundary]", this.props.sectionName ?? "root", error, info);
  }

  private handleReset = (): void => {
    this.setState({
      hasError: false,
      error: null,
      componentStack: null,
    });
    this.props.onReset?.();
  };

  render(): ReactNode {
    if (!this.state.hasError) {
      return this.props.children;
    }

    const { sectionName } = this.props;
    const { error, componentStack } = this.state;
    const heading = sectionName
      ? `Ocorreu um erro em ${sectionName}`
      : "Ocorreu um erro inesperado";

    return (
      <div className="error-boundary" role="alert">
        <div className="error-boundary-header">
          <h2>{heading}</h2>
          <p>
            Esta seção encontrou uma falha de renderização e foi isolada para proteger o restante do
            aplicativo.
          </p>
        </div>

        <div className="error-boundary-actions">
          <button type="button" className="btn btn-primary" onClick={this.handleReset}>
            Recarregar seção
          </button>
        </div>

        {error && (
          <details className="error-boundary-details">
            <summary>Detalhes técnicos</summary>
            <pre className="console-box">
              {error.message}
              {error.stack ? `\n\n${error.stack}` : ""}
              {componentStack ? `\n\nComponent stack:${componentStack}` : ""}
            </pre>
          </details>
        )}
      </div>
    );
  }
}
