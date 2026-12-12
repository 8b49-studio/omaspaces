---
name: omaspaces
description: Use headed Google Chrome on this Omarchy desktop when the user requests OmaSpaces or the agent runs under omaspaces run. Work in a background Space and ask the user to take control for sign-in or approval.
---

# OmaSpaces

Read `omaspaces run ego-browser skill` before operating the browser. Confirm that the guide starts with OmaSpaces. Use `omaspaces run ego-browser nodejs` for every script, including after a shell or agent restart. These commands target this Linux desktop. Plain `ego-browser` outside the wrapper can reach a different browser or host.

Use the requested local profile. Match its ID with `await profiles()` before calling `await taskSpace(name, {profileId})`. A named profile supports several independent windows. Choose a unique task name to open a new Space on it. Sign-in, sign-out and site data affect every Space on that profile. Use the numeric ID to resume your own task. A name matching a profile in another browser does not imply a signed-in session. If the requested profile is unavailable, report that to the user. Do not silently switch profiles, use a temporary Space for a signed-in task, or close somebody else's Space.

For a disposable task, omit the profile ID. Choose a unique task name and save the numeric ID and page label for the next turn.

```bash
omaspaces run ego-browser nodejs <<'JS'
const task = await taskSpace("Inspect release notes")
const page = task.page("p1")
console.log({spaceId: task.spaceId, page: page.label})
await page.goto("https://example.org")
console.log(await page.snapshot())
JS
```

Keep the browser in the background. For sign-in, MFA, permission prompts or a decision, call `await task.handOff()`. Tell the user what is needed and how to open the picker with **Super + Alt + B**. They return control with **Super + Alt + R** in Chrome. Wait with `await task.waitForControl({timeout: 300000})` and check `resumed`, or end the turn. Never return control on the user's behalf.

After a confirmed handback in another turn, use `await takeOverTaskSpace(id)` and inspect `task.userPage()` before continuing. Finish only your own Space with `await task.finish({keep: []})` when done. Keep requested pages open with `keep: ["p1"]` instead.
