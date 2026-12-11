import type { SessionState } from "../../shared/api/types";
import { STATE_LABEL } from "./status";

/** Colour is never the only signal: the label is always present for assistive tech and tooltips. */
export function StatusDot({ state }: { state: SessionState }) {
  return <span className={`dot dot-${state}`} role="img" aria-label={STATE_LABEL[state]} title={STATE_LABEL[state]} />;
}
