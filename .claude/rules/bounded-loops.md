# Loops are bounded

Every loop has a short timeout or a maximum iteration count: in shell commands, scripts, agent
briefs and the code itself.

- Shell: no bare `while` or `until`. Count the turns (`for i in $(seq 1 60)`) or wrap the loop in
  `timeout`.
- Never wait for a process by its name: `until ! pgrep -f "<name>"` matches the waiting shell's
  own command line and never ends. Run the command in the foreground under `timeout`, or wait on
  its PID (`timeout 600 tail --pid=$pid -f /dev/null`).
- Don't poll for a background task the harness tracks: it tells you when the task ends.
- Agents: put this rule in the brief of every agent that builds or tests, and when it reports,
  stop any shell it left behind (`ps`).
- Code: a search or a march that could run on takes an iteration cap, counted against the work
  budget where there is one (the kernel's `EXTREME_NARROWS` in `native/boolean.rs`).
