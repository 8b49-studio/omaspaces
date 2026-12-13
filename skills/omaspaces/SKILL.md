---
name: omaspaces
description: Drive a task tab in the native OmaSpaces preview on Omarchy.
---

# OmaSpaces

Choose the local executable explicitly. Use the same OMASPACES_PROFILE for the running window and the client. A matching name in another browser does not share cookies. Use this preview with synthetic data. Never take over another task.

```sh
omaspaces nodejs <<'JS'
const task = await createTaskSpace("Check docs", {profileId: "personal"})
console.log(task.spaceId)
const page = task.page("p1")
await page.goto("https://example.org")
console.log(await page.snapshot())
JS
```

Save the numeric ID. Resume with `const task = await useTaskSpace(id)` while that window stays open. Use `await profiles()` to see the selected profile. Snapshot returns body text. The preview accepts a CSS selector for `await page.click("button")`. Check the resulting page before continuing.

For user input, call `await task.handOff()`. Ask the user to select **Return to agent** in the window. Only resume after `await task.waitForControl({timeout: 300000})` succeeds. A timeout leaves control with the user. Read a fresh snapshot. Close only your own task with `await task.finish({keep: []})`. To leave it open, use `keep: ["p1"]`.

On a Mac configured for Ego Lite use its own `ego-browser skill` and `ego-browser nodejs`. Do not alias commands globally or reuse task IDs across hosts.
