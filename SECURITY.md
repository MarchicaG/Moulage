# Security

## What counts

Moulage opens project files (`.mou.json`) that may come from someone else. A file that makes the
app crash, hang, use memory without bound, or, in the desktop app, read or write a file the user
did not choose, is a security problem. So is anything in the desktop shell
(`apps/desktop/src-tauri`) that lets the page reach the disk beyond the four file commands
described in `apps/desktop/README.md`.

A wrong pattern is a serious bug, but not a security one: open a normal issue.

## How to report

Please do not open a public issue for a security problem.

Use GitHub's private vulnerability reporting: the "Report a vulnerability" button under the Security
tab of the repository. Only the maintainers can read it.

Say what you did, what happened, and attach the file if there is one.

## Versions

There are no releases yet: only the `main` branch is looked after.
