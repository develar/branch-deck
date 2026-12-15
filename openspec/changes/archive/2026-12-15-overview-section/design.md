# Design

## Decision

Overview is the present-day section of Landing, named Now, rather than a fourth main view. This keeps the header
indicator's destination with the plan and the Safe Push statistics that describe the same path into master, while
giving the section the full area previously available to the separate view.

The first show of Landing selects Now in each window session. The header indicator explicitly selects Now before showing
Landing; switching to another main view preserves the user's selected section. The view switcher and its native/custom
menu accelerators therefore remain Branches, Reviews and Landing on ⌘1–⌘3.

The overview card stays a lazily rendered section of Landing, without its own view heading or focus target. It is only
rendered while visible, retaining its current refresh and queue behavior while avoiding work when another Landing
section or main view is shown. Landing owns the heading and receives focus when the main view changes.

## Consequences

- The existing overview content remains intact; its section selection is represented by `LandingSection`.
- The native View menu and the custom title bar no longer have an Overview command or ⌘4.
- The session-only Landing section state defaults to Now, but remains unchanged on main-view switches.