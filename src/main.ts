import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

type BuddyAction = "Silent" | "DryQuip" | "OfferHelp";
type RewardFeedback = "Engaged" | "Dismissed";
type Gesture = "idle" | "nudge" | "point" | "circle";

interface BuddyResponse {
  action: BuddyAction;
  message: string;
  diagnosis: string | null;
  next_step: string | null;
  source: string;
}

interface BuddyState {
  last_response: BuddyResponse | null;
}

const dom = {
  bubble: document.getElementById("speech-bubble") as HTMLElement,
  message: document.getElementById("bubble-message") as HTMLElement,
  nextStep: document.getElementById("bubble-next-step") as HTMLElement,
  btnThanks: document.getElementById("btn-thanks") as HTMLButtonElement,
  btnDismiss: document.getElementById("btn-dismiss") as HTMLButtonElement,
  buddy: document.getElementById("buddy") as HTMLElement,
};

const DRAG_THRESHOLD_PX = 4;

let useCircleNext = false;
let isBusy = false;
let didDrag = false;
let pointerStart: {
  screenX: number;
  screenY: number;
} | null = null;

function setGesture(gesture: Gesture): void {
  dom.buddy.dataset.gesture = gesture;
}

function nextOfferHelpGesture(): Gesture {
  const gesture: Gesture = useCircleNext ? "circle" : "point";
  useCircleNext = !useCircleNext;
  return gesture;
}

function hideBubble(): void {
  dom.bubble.hidden = true;
  dom.message.textContent = "";
  dom.nextStep.textContent = "";
  dom.nextStep.hidden = true;
  setGesture("idle");
}

function renderUtterance(response: BuddyResponse | null): void {
  if (!response || response.action === "Silent") {
    hideBubble();
    return;
  }

  dom.message.textContent = response.message;

  const nextStep = response.next_step?.trim() ?? "";
  if (nextStep.length > 0) {
    dom.nextStep.textContent = nextStep;
    dom.nextStep.hidden = false;
  } else {
    dom.nextStep.textContent = "";
    dom.nextStep.hidden = true;
  }

  dom.btnThanks.disabled = false;
  dom.btnDismiss.disabled = false;
  dom.bubble.hidden = false;

  if (response.action === "DryQuip") {
    setGesture("nudge");
  } else {
    setGesture(nextOfferHelpGesture());
  }
}

async function handleFeedback(feedback: RewardFeedback): Promise<void> {
  if (isBusy) return;
  isBusy = true;
  dom.btnThanks.disabled = true;
  dom.btnDismiss.disabled = true;

  try {
    await invoke("submit_feedback", { feedback });
  } catch (err) {
    console.error("submit_feedback failed:", err);
  } finally {
    hideBubble();
    isBusy = false;
  }
}

async function handleCheckNow(): Promise<void> {
  if (isBusy) return;
  isBusy = true;

  try {
    await invoke<BuddyResponse | null>("trigger_check_now");
  } catch (err) {
    console.error("trigger_check_now failed:", err);
  } finally {
    isBusy = false;
  }
}

function setupBuddyInteraction(): void {
  const appWindow = getCurrentWindow();

  dom.buddy.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) {
      pointerStart = null;
      return;
    }
    didDrag = false;
    pointerStart = {
      screenX: event.screenX,
      screenY: event.screenY,
    };
  });

  window.addEventListener("pointermove", (event) => {
    if (!pointerStart || didDrag) return;
    const dist = Math.hypot(
      event.screenX - pointerStart.screenX,
      event.screenY - pointerStart.screenY
    );
    if (dist > DRAG_THRESHOLD_PX) {
      didDrag = true;
      pointerStart = null;
      void appWindow.startDragging().catch((err) => {
        console.error("startDragging failed:", err);
      });
    }
  });

  window.addEventListener("pointerup", () => {
    pointerStart = null;
  });

  dom.buddy.addEventListener("click", () => {
    if (didDrag) {
      didDrag = false;
      return;
    }
    void handleCheckNow();
  });

  dom.buddy.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void handleCheckNow();
    }
  });
}

async function init(): Promise<void> {
  dom.btnThanks.addEventListener("click", () => {
    void handleFeedback("Engaged");
  });

  dom.btnDismiss.addEventListener("click", () => {
    void handleFeedback("Dismissed");
  });

  setupBuddyInteraction();

  try {
    await listen<BuddyResponse>("stupsy://utterance", (event) => {
      renderUtterance(event.payload);
    });

    const state = await invoke<BuddyState>("get_buddy_state");
    renderUtterance(state.last_response);
  } catch (err) {
    console.error("Stupsy IPC init failed:", err);
  }
}

window.addEventListener("DOMContentLoaded", () => {
  void init();
});
