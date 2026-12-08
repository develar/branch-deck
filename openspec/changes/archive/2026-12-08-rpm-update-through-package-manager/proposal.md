# Proposal

## Why

Every update of an RPM install failed on Fedora 43 and later: "Cannot install the update: Failed to install update:
Failed to install package". The updater plugin installs an RPM with `pkexec rpm -U`, and the RPM of a release has no GPG
signature. RPM 6 checks signatures by default (`%_pkgverify_level all`), so `rpm -U` refuses the package. dnf 5, which
`install.sh` uses, skips the OpenPGP check of a local file, and installs the same package. A failed install also lost
the downloaded update: the Setup dot no longer offered it until the next check, up to six hours later.

## What Changes

- An RPM update installs through the package manager of the system, as root through `pkexec`. The managers are tried
  in this order:
  - `dnf install -y --setopt=*.skip_if_unavailable=True`;
  - else `zypper --non-interactive install --allow-unsigned-rpm`;
  - else `rpm -U`.
- The app first checks the update's minisign signature, the second check that the plugin's own install makes.
- The exit code of pkexec and of the manager gives the reason of a failure: a dismissed dialog, no authorization, a
  locked package manager. A failure for any other reason names the manager's last line and the `install.sh` command.
- A failed install keeps the downloaded update ready to install again.
- Every other bundle (deb, AppImage, macOS, Windows) installs through the plugin, as before.
