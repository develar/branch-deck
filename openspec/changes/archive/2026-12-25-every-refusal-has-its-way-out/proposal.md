# Proposal

## Why

Rust refused and the page showed the text: "Holds parked docs: land the stack in pieces", "Blocked by auth: fix it
first", a read that failed. The way out was in the words, and the user had to find it. A toast had a button the popover
of the same refusal did not.

## What Changes

- One rule, `domain_policy::exits`, names the ways out of every reason; a reason without one says so in the rule.
- The popover, the toast, the menus and `brd` offer the same ways out.
- A start refused by a failed read offers Retry.

Capabilities: `branch/refusals` (new).
