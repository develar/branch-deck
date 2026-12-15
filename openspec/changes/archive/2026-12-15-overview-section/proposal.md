# Proposal

## Why

Overview and Landing's Plan describe the same work on its way into master from different angles. Giving them separate
tabs makes one subject look like two destinations and leaves the Landing tab without its present-day view.

## What Changes

- Make the current overview the Now section of Landing, before Plan and Statistics; Now is the default section.
- The header indicator opens Landing → Now. Landing keeps its selected section when another main view shows.
- Keep three main views: Branches, Reviews and Landing. Remove the separate Overview view, its View menu command and
  ⌘4; ⌘1–⌘3 continue to switch the main views.
- Keep the overview card's existing content and behavior, but render it as a Landing section without a second view
  heading.
- Update the relevant OpenSpec requirements, design and contributing docs, and E2E coverage.

Capabilities: `repository/landing-overview`, `repository/main-views`, `repository/title-bar`, `repository/command-palette`.