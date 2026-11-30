## MODIFIED Requirements

### Requirement: Windows: The life of a place reaches the window registry

`x-air-app/viewClosed` MUST forget the page and the window of the instance. `x-air-app/viewShown` is the show of the
window, and the end of a page link forgets nothing.

#### Scenario: A closed review tab
- **WHEN** air-ide sends `viewClosed` of a review tab
- **THEN** brd forgets its page and its window, as when a review window closes
