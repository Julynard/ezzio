// Dragging session rows onto a sidebar group, with plain pointer events.
// (HTML5 drag-and-drop can't be used: the window keeps OS file drops on, so
// files from Explorer can be dropped on a terminal tab.)
import { useEffect, useRef, useState } from "react";

type Point = { x: number; y: number };

export function dragStarted(start: Point, now: Point): boolean {
  return Math.hypot(now.x - start.x, now.y - start.y) >= 6;
}

export type RowDrag = {
  // Rows being dragged and where the pointer is; null when not dragging.
  drag: { ids: string[]; at: Point } | null;
  // The group under the pointer.
  overGroup: number | null;
  start: (e: React.PointerEvent, ids: string[]) => void;
  // True right after a drag ended, so the row's click is ignored.
  justDragged: () => boolean;
};

function groupAt(p: Point): number | null {
  const el = document.elementFromPoint(p.x, p.y)?.closest("[data-group-id]");
  const id = el?.getAttribute("data-group-id");
  return id ? Number(id) : null;
}

export function useRowDrag(onDrop: (group: number, ids: string[]) => void): RowDrag {
  const [drag, setDrag] = useState<{ ids: string[]; at: Point } | null>(null);
  const [overGroup, setOverGroup] = useState<number | null>(null);
  const pending = useRef<{ ids: string[]; start: Point } | null>(null);
  const ended = useRef(0);

  useEffect(() => {
    const move = (e: PointerEvent) => {
      const p = pending.current;
      if (!p) return;
      const at = { x: e.clientX, y: e.clientY };
      if (!drag && !dragStarted(p.start, at)) return;
      setDrag({ ids: p.ids, at });
      setOverGroup(groupAt(at));
    };
    const up = (e: PointerEvent) => {
      const p = pending.current;
      pending.current = null;
      if (p && drag) {
        const g = groupAt({ x: e.clientX, y: e.clientY });
        if (g !== null) onDrop(g, p.ids);
        ended.current = Date.now();
      }
      setDrag(null);
      setOverGroup(null);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    return () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", up); };
  }, [drag, onDrop]);

  return {
    drag,
    overGroup,
    start: (e, ids) => {
      if (e.button !== 0) return;
      pending.current = { ids, start: { x: e.clientX, y: e.clientY } };
    },
    justDragged: () => Date.now() - ended.current < 200,
  };
}
