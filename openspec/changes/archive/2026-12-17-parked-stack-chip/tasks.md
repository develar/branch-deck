# Tasks

- [x] Split active and parked descendants in `src/components/branch/StackChip.tsx` and filter by section in `src/hooks/useStackStates.ts`.
- [x] Pass `inParked` in `src/components/branch/BranchTableCard.tsx` to omit `StackChip` inside the Parked card.
- [x] Open a collapsed Parked card in `expandStackOf` (`src/stores/stack-collapse.ts`) and keep active filters when revealing a parked branch in `useRevealClearsFilter` (`src/hooks/useBranchFilter.ts`).
- [x] Add E2E tests in `tests/e2e/parked-branches/parked-branches.spec.ts` covering mixed and all-parked stacks, filter interaction, and parked stack roots inside Parked.
