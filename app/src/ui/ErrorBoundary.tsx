import { Component, type ReactNode } from "react";

type Props = { name: string; children: ReactNode; whole?: boolean };
type State = { error: Error | null };

// A screen that crashes shows this instead of taking the whole window down;
// the other screens and the open sessions keep working.
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error) {
    console.error(`${this.props.name} crashed:`, error);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <section className="screen crashed" role="alert">
        <h2>{this.props.name} hit a problem</h2>
        <p className="meta">
          {this.props.whole ? "Your Claude Code sessions keep running." : "The rest of Ezzio still works, and your Claude Code sessions keep running."}
        </p>
        <pre className="mono meta crashed-msg">{error.message || String(error)}</pre>
        <span className="row-line">
          <button className="btn primary" onClick={() => this.setState({ error: null })}>Try again</button>
          {this.props.whole && <button className="btn" onClick={() => location.reload()}>Reload Ezzio</button>}
        </span>
      </section>
    );
  }
}
