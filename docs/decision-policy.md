# Decision policy

Files: `src-tauri/src/adapters/mod.rs` (`HeuristicClassifierAdapter`), `src-tauri/src/domain/bandit.rs`, `src-tauri/src/lib.rs` (`evaluate_and_maybe_speak`)

Deciding whether to speak has two stages. A fast, interpretable **System-1** classifier scores the situation. Then a **contextual bandit** picks what to do, and it learns from feedback.

## System 1: `HeuristicClassifierAdapter`

This implements `DecisionClassifierPort` and maps `BehaviorFeatures` to a `StuckAssessment`.

**`is_stuck_prob`** depends on `stuck_kind`:

| `stuck_kind` | `is_stuck_prob` |
|---|---|
| `RevisitLoop` | 0.45 + 0.5 · revisit_score |
| `PingPongLoop` | 0.45 + 0.5 · pingpong_score |
| `Idle` | 0.35 + 0.55 · idle_score |
| `SemanticStagnation` | 0.40 + 0.5 · stagnation |
| `Flow` | 0.08 |

**`interruptibility`** is 0.1 in Flow, 0.85 when idle for 15 s or more, and 0.6 otherwise.

## Bandit: `ContextualBandit`

The bandit is a LinUCB with a *diagonal* approximation of A (no matrix inversion) and two arms, **quip** and **help**.

- **Context:** `x = [1, is_stuck_prob, interruptibility, revisit_score, pingpong_score]`.
- **Arm score:** `θᵀx + α·sqrt(xᵀA⁻¹x)`, with α = 0.45. A prior is added on top: quip gets +0.25·interruptibility and help gets +0.35·is_stuck_prob.
- **Choice:** if both scores are ≤ `silence_threshold` (0.55), the action is **Silent**. Otherwise the higher score wins, and help wins ties.

### Forced checks

When the user clicks the buddy (`force_check = true`), the cooldowns are skipped. If the bandit picks Silent and the user is *not* in Flow, the result is overridden: `OfferHelp` if `is_stuck_prob` ≥ 0.7, otherwise `DryQuip`.

### Rewards and persistence

`submit_feedback` updates the arm that produced the last response, using the latest assessment and features.

| `RewardFeedback` | Reward |
|---|---|
| `Engaged` | +1.0 |
| `Ignored` | −0.1 (defined, but nothing sends it yet) |
| `Dismissed` | −1.0 (also starts the tracker's dismiss cooldown) |

The whole `ContextualBandit` is serialised with serde to `<app_data_dir>/bandit_state.json` after every feedback and loaded at startup. On macOS that is `~/Library/Application Support/com.stupsy.app/`. Delete the file to reset what it has learned.

If you change the struct (fields, `DIM`), old state files will fail to deserialise and are silently replaced with defaults.
