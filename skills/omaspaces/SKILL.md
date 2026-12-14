---
name: omaspaces
description: Drive labeled task pages in the local OmaSpaces preview on rogo.
---

# OmaSpaces

Use this preview only on rogo with synthetic data. Choose the local executable explicitly. Never alias or intercept the global `ego-browser` command. Use the same `OMASPACES_PROFILE` for the running window and the client. Check the configured profile with `await profiles()`. A matching name in another browser does not share cookies.

```sh
omaspaces nodejs <<'JS'
const task = await createTaskSpace("Check docs")
console.log(task.spaceId)
const page = task.page("p1")
await page.goto("https://example.org")
await page.waitForSelector("h1", {timeout: 5000})
console.log(await page.snapshot())
console.log(await page.ax())
JS
```

Save the numeric ID. Use `const task = await useTaskSpace(id)` in a later command while the task is attached. Only operate on your own tasks.

The legacy `taskSpace("Bench")` form creates a task or uses the only matching name in this profile. It rejects ambiguous names and detached tasks. Prefer explicit IDs for new scripts.

On an explicit `goto` between paths on one HTTP origin, the preview loads `about:blank` first so the next document accepts input in the background. This can add a history entry. Verify the destination after navigation.

## Pages and actions

The first `goto` on a new label such as `task.page("form")` opens that page. List labels with `await task.pages()`. Use `snapshot()` for body text and `ax()` for the accessibility tree. Read fresh references after navigation or handback.

On a synthetic form, use `await page.fill("#name", "Sample")` and `await page.click("button")`. Both accept CSS selectors or an actual reference from the latest tree, in the form `"@<loader>-<node>"`. Use CSS for `waitForSelector`. Verify the effect of a click before continuing.

## Control and recovery

For user input, call `await task.handOff("form")` with the page label. Omitting the label selects `p1`. Ask the user to select **You · Return** (Ctrl+Shift+R) in the window. Resume only after `await task.waitForControl({timeout: 300000})` succeeds. A timeout leaves control with the user.

Pass `{timeout, signal}` as the final options object to limit a request in milliseconds or cancel it with an AbortController. Requests default to 30 seconds. Control waits default to five minutes. Both waits accept `interval` in milliseconds and poll every 100 ms by default. Cancellation stops the client waiting. An action may already have run. Check the page before trying again.

Tasks are ephemeral by default. For recovery across restarts, create a task with `await createTaskSpace("Check docs", {durable: true})`. Find the new ID for your saved task in `await listTaskSpaces()`. Each entry reports `spaceId`, `name`, `durable`, `labels`, `agent` and `attached`. After a restart, use `const task = await reattachTaskSpace(id)` for your detached durable task and obtain fresh page handles.

Call `await task.finish({keep: ["p1"]})` to retain only that page, or `await task.finish({keep: []})` to close the task.

## Full Chromium development launcher

When working with the Chromium development build, use `omaspaces-chromium` explicitly. An existing foreground `agent` controller must be running for your chosen profile. Use `task list` for current IDs and `tasks` to inspect offline checkpoints. Prefer the [native task commands](../../chromium/README.md#native-task-commands) for short operations. For a sequence of actions use `omaspaces-chromium nodejs` with the same profile and the JS examples above.

After `task handoff ID PAGE`, use `task wait ID 300000` and let the user return control from their controller terminal. A timeout leaves the task with the user. After a restart, find your detached task by name and labels before running `task attach ID`. A pending handoff must be resolved by the user first.

For two to four pages across attached Chromium tasks, prefer a single
`omaspaces-chromium task read 12 p1 17 form` or
`await snapshotTaskPages([[12, "p1"], [17, "form"]])` in the Chromium JS client.
Substitute the actual IDs and labels. Results follow request order. A pending
handoff blocks the whole group. Read other tasks separately while waiting.
