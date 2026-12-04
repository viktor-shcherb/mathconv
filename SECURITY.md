# Security policy

## Supported versions

mathconv has not reached a stable version yet, and only the latest
release is supported. Security fixes ship in a new release; older
releases do not receive backports.

## What counts as a security problem

mathconv parses markup that often comes from untrusted sources, such as
scraped web pages and user uploads. A report is a security problem when
an input can harm the program or the page that runs the conversion:

- a crash or panic, in Rust or through the Python binding;
- a hang, or memory or time far out of proportion to the size of a
  small input;
- any memory-safety problem;
- in the playground on [mathconv.dev](https://mathconv.dev/), any pasted
  input that runs script or loads remote content.

A formula that converts to the wrong LaTeX or text is an ordinary bug.
Report it in public with the
[wrong-conversion form](https://github.com/viktor-shcherb/mathconv/issues/new/choose).

## Reporting a vulnerability

Please do not open a public issue for a security problem. Report it
privately through
[GitHub private vulnerability reporting](https://github.com/viktor-shcherb/mathconv/security/advisories/new)
(the Security tab of the repository, then "Report a vulnerability").
If you do not have a GitHub account, write to
[security@mathconv.dev](mailto:security@mathconv.dev) instead.

A useful report includes:

- the input that triggers the problem, reduced as far as you can;
- the mathconv version, from `pip show mathconv` or `npm ls @mathconv/mathconv`, or the commit;
- the call and options you used, or what you did in the playground;
- what happened: the error, the time or memory taken, or what the
  page loaded or ran.

## What to expect

mathconv is maintained by one person. You can expect an
acknowledgement within a few days and an honest assessment after
that. A confirmed problem is fixed in the next release, and the
advisory credits you unless you prefer otherwise. There is no bug
bounty.
