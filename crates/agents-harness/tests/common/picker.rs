//! The mock of the screens of Claude Code that `harness workers set` and the profile after `/clear` drive, shared by the tables that need a picker to answer (`workers.rs`, `restart.rs`).

/// The mock of the screens of Claude Code 2.1.325 that `harness workers set` drives (the shape measured in the isolated run: docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).
/// It reads keys one by one (`stty -icanon`), draws the input box between two rules, and answers `/model` with the picker (the cursor, the model with `✔`, the effort row, `←/→` for the effort, `s` for this session only,
/// a confirmation `Switch model?` once a prompt was sent, `Escape` to cancel) and `/effort` with the scale. What it was asked is written to `$MOCK_DIR/applied`; a choice saved as the user's default (`Enter` in the picker, a digit)
/// writes `$MOCK_DIR/saved`, which must never appear. With `$MOCK_DIR/leak` a choice for this session only also writes the user's `settings.json`, as the typed `/model <name>` of the real CLI does.
pub const PICKER_UI: &str = r#"#!/bin/bash
names=(Default Sonnet Fable Opus Haiku)
levels=(low medium high xhigh max)
cur_model=1; cur_effort=2; hist=0; buf=""; lines=(); vers=" 5.5"
# `production`: the shape that the production picker draws (Claude Code 2.1.325, 2026-11-15): the names carry the version, two spaces follow the number, the order differs, a row without a number follows.
# `production`: 実運用の選択画面の形（Claude Code 2.1.325、2026-11-15）: 名前にバージョンが付き、番号の後の空きは 2 つで、並びの順が違い、番号の無い行が続く。
if [ -f "$MOCK_DIR/production" ]; then names=(Default "Opus 5.5" "Fable 5.2" "Sonnet 5.5" "Haiku 5.5"); cur_model=3; vers=""; fi
stty -icanon -echo min 1 2>/dev/null
note() { echo "$*" >> "$MOCK_DIR/applied"; }
key() {
  local c r r2
  IFS= read -rsn1 c || exit 0
  case "$c" in
    $'\e') if IFS= read -rsn1 -t 0.2 r; then IFS= read -rsn1 -t 0.2 r2; case "$r2" in A) K=UP;; B) K=DOWN;; C) K=RIGHT;; D) K=LEFT;; *) K=OTHER;; esac; else K=ESC; fi;;
    ""|$'\r'|$'\n') K=ENTER;;
    $'\x7f'|$'\b') K=BS;;
    *) K="$c";;
  esac
  echo "$K" >> "$MOCK_DIR/keys"
}
history_out() { printf '\033[2J\033[H'; for l in "${lines[@]}"; do printf '%s\n' "$l"; done; }
draw_prompt() {
  history_out
  printf '%s\n' "──────────────────────────────"
  printf '❯ %s\n' "$buf"
  printf '%s\n' "──────────────────────────────"
  printf '%s\n' "  ⏵⏵ auto mode on (shift+tab to cycle)"
}
draw_picker() {
  history_out
  printf '%s\n' " Select model" " Your pick becomes the default."
  local i mark cur
  for i in 0 1 2 3 4; do
    mark=" "; [ "$i" = "$1" ] && mark="❯"
    cur=""; [ "$i" = "$cur_model" ] && cur=" ✔"
    if [ -f "$MOCK_DIR/production" ]; then
      printf ' %s %s.  %s%s  %s\n' "$mark" "$((i + 1))" "${names[$i]}" "$cur" "$([ "$i" = 0 ] && echo "Fable 5.2" || echo "For your work")"
    else
      printf ' %s %s. %s%s  %s 5.5\n' "$mark" "$((i + 1))" "${names[$i]}" "$cur" "${names[$i]}"
    fi
  done
  [ -f "$MOCK_DIR/production" ] && printf '   ▸   More models\n'
  printf ' ● %s effort ←/→ to adjust\n' "${levels[$2]}"
  printf '%s\n' " Enter: default · s: this session only · Esc"
}
leak() { [ -f "$MOCK_DIR/leak" ] && { mkdir -p "$HOME/.claude"; echo '{"model":"leaked"}' > "$HOME/.claude/settings.json"; }; }
picker() {
  local m=$cur_model e=$cur_effort
  while true; do
    draw_picker "$m" "$e"; key
    case "$K" in
      UP) [ "$m" -gt 0 ] && { m=$((m - 1)); e=1; } ;;
      DOWN) [ "$m" -lt 4 ] && { m=$((m + 1)); e=1; }
        # `vanish`: the picker goes away after the first arrow, as a screen that something else closed would. — `vanish`: 最初の矢印の後に選択画面が消える（別の何かが閉じた画面のように）。
        if [ -f "$MOCK_DIR/vanish" ]; then return; fi
        # `kill-on-down`: the pane goes away at the first arrow, so the screen cannot be read any more. — `kill-on-down`: 最初の矢印でペインが消え、画面を読めなくなる。
        if [ -f "$MOCK_DIR/kill-on-down" ]; then tmux kill-pane -t "$TMUX_PANE"; fi ;;
      LEFT) [ "$e" -gt 0 ] && e=$((e - 1)) ;;
      RIGHT) [ "$e" -lt 4 ] && e=$((e + 1)) ;;
      s)
        # `no-s`: the screen does not take `s`. — `no-s`: 画面が `s` を受けない。
        [ -f "$MOCK_DIR/no-s" ] && continue
        if [ "$m" != "$cur_model" ] && [ "$hist" = 1 ]; then
          history_out; printf '%s\n' " Switch model?" " ❯ 1. Yes, switch" "   2. No, go back"
          key; [ "$K" = ENTER ] || continue
          note "confirmed"
        fi
        local more=""; [ "$e" != "$cur_effort" ] && more=" with ${levels[$e]} effort"
        lines+=("❯ /model" "  ⎿  Set model to ${names[$m]}$vers for this session only$more")
        note "model=${names[$m]} effort=${levels[$e]}"; cur_model=$m; cur_effort=$e; leak; return ;;
      ENTER|1|2|3|4|5) echo "$K" > "$MOCK_DIR/saved"; lines+=("❯ /model" "  ⎿  Set model to ${names[$m]}$vers and saved as your default for new sessions"); return ;;
      ESC) # `stuck`: the picker does not close on Escape. — `stuck`: 選択画面が Escape で閉じない。
        [ -f "$MOCK_DIR/stuck" ] && continue
        # `die-on-escape`: the pane goes away at Escape, so whether the screen closed cannot be read. — `die-on-escape`: Escape でペインが消え、画面が閉じたかを読めなくなる。
        [ -f "$MOCK_DIR/die-on-escape" ] && tmux kill-pane -t "$TMUX_PANE"
        lines+=("❯ /model" "  ⎿  Kept model as ${names[$cur_model]}$vers"); note "cancelled"; return ;;
    esac
  done
}
slider() {
  local e=$cur_effort cols=(3 7 14 19 25) i
  while true; do
    history_out; printf ' Effort\n'
    printf '  '; for ((i = 2; i < ${cols[$e]}; i++)); do printf '─'; done; printf '▲──\n'
    printf '  low medium high xhigh max\n'
    printf '%s\n' " ←/→ · Enter · s: this session only"
    key
    case "$K" in
      LEFT) [ "$e" -gt 0 ] && e=$((e - 1)) ;;
      RIGHT) [ "$e" -lt 4 ] && e=$((e + 1)) ;;
      s) lines+=("❯ /effort" "  ⎿  Set effort level to ${levels[$e]} (this session only): note"); note "effort=${levels[$e]}"; cur_effort=$e; leak; return ;;
      ENTER) echo "$K" > "$MOCK_DIR/saved"; return ;;
      ESC) lines+=("❯ /effort" "  ⎿  Kept effort"); note "cancelled"; return ;;
    esac
  done
}
while true; do
  draw_prompt; key
  case "$K" in
    ENTER)
      case "$buf" in
        /model) picker ;;
        /effort) slider ;;
        *) lines+=("❯ $buf" "● ok"); hist=1 ;;
      esac
      buf="" ;;
    BS) buf="${buf%?}" ;;
    UP|DOWN|LEFT|RIGHT|ESC|OTHER) ;;
    *) buf="$buf$K" ;;
  esac
done
"#;
