# Security policy

## Supported versions

Only the latest release gets security fixes.

## Reporting a vulnerability

Report it privately through GitHub's
[private vulnerability reporting](https://github.com/paxel/grimdawnresistor/security/advisories/new)
(the repository's **Security** tab, **Report a vulnerability**). Do not open a public issue,
pull request or discussion for it.

Describe what an attacker gains: a savegame, stash or game file that makes gdr run something,
write outside its own files, or take all memory. gdr only reads the game and its savegames, sends
nothing over the network and keeps no password or token. The report and its fix are discussed in
that advisory, which stays private until a release with the fix is out.

## What is already checked

gdr is held to the [paxel/gates](https://github.com/paxel/gates) standard: CodeQL, OpenSSF
Scorecard, SonarQube Cloud, OSV-Scanner with a licence allowlist, the alert gate, a coverage
floor, weekly fuzzing of the readers of savegames and game files, and a lint set that forbids
`unsafe` and panics outside tests. Every release carries a build provenance attestation, its
Sigstore bundle and a source SBOM.
