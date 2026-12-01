## REMOVED Requirements

### Requirement: The files of each reviewer group (Safe Push popover): The files come from Patronus, else the owners

**Reason**: Patronus names the files of every group of an ownership rule; the `OWNERSHIP` files no longer give a group
Patronus sent without paths its files

**Migration**: `Code-owner review: Each reviewer group names the files it has to review` of `branch/patronus`

### Requirement: The files of each reviewer group (Safe Push popover): A group only Patronus knows stays without files

**Reason**: every group Patronus names no paths of stays without files, not only a delegated one

**Migration**: `Code-owner review: Each reviewer group names the files it has to review` of `branch/patronus`
