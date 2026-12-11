import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { XIcon } from "lucide-react";
import { z } from "zod";
import { Button } from "@/components/ui/button";

// Mirrors src-tauri/src/domain/mod.rs; parsed at the IPC boundary so Rust/TS drift fails loudly.
const BuddyAction = z.enum(["Silent", "DryQuip", "OfferHelp"]);
const RewardFeedback = z.enum(["Engaged", "Ignored", "Dismissed"]);

const BuddyResponse = z.object({
  action: BuddyAction,
  message: z.string(),
  diagnosis: z.string().nullable(),
  next_step: z.string().nullable(),
  source: z.string(),
});
type BuddyResponse = z.infer<typeof BuddyResponse>;

const BuddyState = z.object({
  last_response: BuddyResponse.nullable(),
});

type RewardFeedback = z.infer<typeof RewardFeedback>;
type Gesture = "idle" | "nudge" | "point" | "circle";

const DRAG_THRESHOLD_PX = 4;

export default function App() {
  const [utterance, setUtterance] = useState<{ response: BuddyResponse; gesture: Gesture } | null>(null);
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);
  const useCircleNext = useRef(false);
  const didDrag = useRef(false);
  const pointerStart = useRef<{ x: number; y: number } | null>(null);

  function show(response: BuddyResponse | null) {
    if (!response || response.action === "Silent") {
      setUtterance(null);
      return;
    }
    let gesture: Gesture = "nudge";
    if (response.action === "OfferHelp") {
      gesture = useCircleNext.current ? "circle" : "point";
      useCircleNext.current = !useCircleNext.current;
    }
    setUtterance({ response, gesture });
  }

  async function guarded(fn: () => Promise<unknown>) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    try {
      await fn();
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  const feedback = (feedback: RewardFeedback) =>
    guarded(async () => {
      try {
        await invoke("submit_feedback", { feedback });
      } catch (err) {
        console.error("submit_feedback failed:", err);
      } finally {
        setUtterance(null);
      }
    });

  const checkNow = () =>
    guarded(() =>
      invoke("trigger_check_now").catch((err) =>
        console.error("trigger_check_now failed:", err),
      ),
    );

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    (async () => {
      try {
        const off = await listen("stupsy://utterance", (e) => {
          const parsed = BuddyResponse.safeParse(e.payload);
          if (parsed.success) show(parsed.data);
          else console.error("bad stupsy://utterance payload:", parsed.error);
        });
        if (cancelled) return off();
        unlisten = off;
        const state = BuddyState.parse(await invoke("get_buddy_state"));
        if (!cancelled) show(state.last_response);
      } catch (err) {
        console.error("Stupsy IPC init failed:", err);
      }
    })();

    const onMove = (e: PointerEvent) => {
      const start = pointerStart.current;
      if (!start || didDrag.current) return;
      if (Math.hypot(e.screenX - start.x, e.screenY - start.y) > DRAG_THRESHOLD_PX) {
        didDrag.current = true;
        pointerStart.current = null;
        getCurrentWindow()
          .startDragging()
          .catch((err) => console.error("startDragging failed:", err));
      }
    };
    const onUp = () => {
      pointerStart.current = null;
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      cancelled = true;
      unlisten?.();
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, []);

  const nextStep = utterance?.response.next_step?.trim();

  return (
    <main className="stage">
      {utterance && (
        <section className="speech-bubble" aria-label="Stupsy message" aria-live="polite">
          <p className="bubble-message">{utterance.response.message}</p>
          {nextStep && <p className="bubble-next-step">{nextStep}</p>}
          <div className="flex items-center justify-end gap-1.5 pt-0.5">
            <Button size="xs" disabled={busy} onClick={() => feedback("Engaged")}>
              Thanks
            </Button>
            <Button
              size="icon-xs"
              variant="ghost"
              aria-label="Dismiss"
              disabled={busy}
              onClick={() => feedback("Dismissed")}
            >
              <XIcon />
            </Button>
          </div>
        </section>
      )}

      <div
        role="button"
        tabIndex={0}
        className="buddy"
        data-gesture={utterance?.gesture ?? "idle"}
        aria-label="Stupsy — click to check in, drag to move"
        title="Click to check in · Drag to move"
        onPointerDown={(e) => {
          if (e.button !== 0) {
            pointerStart.current = null;
            return;
          }
          didDrag.current = false;
          pointerStart.current = { x: e.screenX, y: e.screenY };
        }}
        onClick={() => {
          if (didDrag.current) {
            didDrag.current = false;
            return;
          }
          void checkNow();
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            void checkNow();
          }
        }}
      >
        <span className="buddy-orbit" aria-hidden="true" />
        <span className="buddy-pointer" aria-hidden="true" />
        <span className="buddy-core" aria-hidden="true" />
      </div>
    </main>
  );
}
