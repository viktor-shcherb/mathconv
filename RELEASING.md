# Releasing mathconv

This guide is for maintainers. It covers versioning, cutting and
publishing a release, and recovering from a failed release.

## Branches

- `dev` receives every change. Maintainers push to it directly, and
  contributors open pull requests against it.
- `main` always points at the latest release. It moves only by
  fast-forwarding to a release commit on `dev`, so its history is a
  linear prefix of the history of `dev`.

`main` is the default branch on GitHub, so the README that visitors see,
with its coverage table, describes the version that `pip install mathconv`
installs.

## Versions

mathconv uses [semantic versioning](https://semver.org/) with the
pre-release forms that Python accepts:

| Version  | Meaning |
|----------|---------|
| `0.1.0a1`  | first alpha of 0.1.0; then `0.1.0a2`, and so on |
| `0.1.0b1`  | first beta |
| `0.1.0rc1` | first release candidate |
| `0.1.0`    | the release |

pip installs a pre-release only with `--pre` (`pip install --pre
mathconv`) or when the exact version is pinned.

Between releases `dev` carries the version of the next release with the
suffix `.dev0`, such as `0.1.0a2.dev0`. A development version is never
published.

The version is defined once, in `[workspace.package]` of the root
`Cargo.toml`, where it is written the way Cargo requires: `0.1.0-a1`
for `0.1.0a1` and `0.1.0-a2.dev0` for `0.1.0a2.dev0`. The commands below
take and print the Python form, which is also the form of the Git tag
(`v0.1.0a1`). maturin converts the Cargo form to the Python form when it
builds the package.

The npm package carries the same version as a semantic version, which
`cargo xtask npm` writes into the package:

| Python      | npm               |
|-------------|-------------------|
| `0.1.0a1`   | `0.1.0-alpha.1`   |
| `0.1.0b1`   | `0.1.0-beta.1`    |
| `0.1.0rc1`  | `0.1.0-rc.1`      |
| `0.1.0`     | `0.1.0`           |
| `0.1.0a2.dev0` | `0.1.0-alpha.2.dev.0` |

npm installs the version that the dist-tag `latest` points to. A release
is published under `latest`. A pre-release is published under `latest`
as long as no release exists, so that `npm install @mathconv/mathconv`
installs the newest pre-release as `pip install --pre mathconv` does;
once a release exists, pre-releases go to `next` and are installed with
`npm install @mathconv/mathconv@next`. `cargo xtask npm --release
<tag>` prints the npm version of a release and its dist-tag, judging
from the `CHANGELOG.md` of the tagged tree.

## What a release publishes

The website is released on its own, as
[Releasing the website](#releasing-the-website) describes.

Pushing the tag `v<version>` starts the `wheels` workflow, which runs
these jobs in this order:

1. `verify` checks that the tag names the version in the tagged tree,
   that the tagged commit is on `main`, and that `CHANGELOG.md` has a
   section for the version. It extracts that section as the release
   notes and reads the version and the dist-tag of the npm package.
2. `sdist` and `wheels` build the source distribution and the wheels of
   every platform, and `npm` builds the npm package and runs its tests.
3. `test` and `test-musllinux` install each wheel on its platform and
   run the Python tests; `npm-test` installs the npm package and runs
   its tests with each supported Node.js LTS release, and
   `npm-test-deno` runs them with Deno.
4. `publish` uploads the source distribution and the wheels to
   [PyPI](https://pypi.org/project/mathconv/) through trusted
   publishing. It runs in the `pypi` environment of the repository.
5. `npm-publish` checks that the tested tarball is `@mathconv/mathconv`
   at the version that `verify` read and publishes it to
   [npm](https://www.npmjs.com/package/@mathconv/mathconv) through trusted
   publishing, with a provenance statement that links the package to
   the workflow run, under the dist-tag that `verify` read. It runs in
   the `npm` environment, independently of `publish`: neither waits for
   the other. The script it runs, `.github/npm-publish.sh`, also runs
   with `--dry-run` in every `npm-test` job, so every push and pull
   request checks the publish command on the tarball it tested.
6. `github-release` creates the GitHub Release for the tag. Its body is
   the changelog section of the version, and the source distribution,
   the wheels, the npm package and `bench/throughput.json`, the speed
   measurement that the release states, are attached to it. A version
   with `a`, `b` or `rc` is marked as a pre-release.

Ordinary pushes and pull requests build and test the wheels and the npm
package but publish nothing.

## Cutting a release

You need push access to the repository, the tools listed in
[Contributing](CONTRIBUTING.md#development-setup), and `gh` signed in to
GitHub.

1. Update `dev` and freeze other pushes to it until the release is
   published:

   ```sh
   git switch dev
   git pull --ff-only origin dev
   ```

   Wait until the `wheels` workflow has passed on this commit: its
   `throughput` job measures the speed that the release states.

2. Read the fragments in `changes/` and make sure they describe what
   users get. Edit a fragment that is unclear; add one for a change that
   has none.

3. Cut the release, for example `0.1.0a1`:

   ```sh
   cargo xtask release 0.1.0a1
   ```

   The command checks that the tree is clean and on `dev`, that the
   version comes after the last release, and that `changes/` holds at
   least one fragment; downloads the measurement of the `throughput`
   job of the commit with [`gh`](https://cli.github.com), writes it to `bench/throughput.json`, and from it the speed sentence of
   the README and, through `cargo xtask eval`, the speed column of the
   coverage tables; runs `cargo xtask check`; sets the version in
   `Cargo.toml` and `Cargo.lock`; writes the fragments, grouped by
   category and dated today, and a paragraph with the measured speed as
   a new section at the top of `CHANGELOG.md`; deletes the fragments;
   writes the section to `target/release-notes.md`; and commits
   everything as `Release 0.1.0a1`. It prints the commands for the
   remaining steps without running them.

4. Review the commit: `git show`. Read the new `CHANGELOG.md` section
   as a user would.

5. Publish. The commands are printed with the real commit hash.
   First push the release commit to `dev`:

   ```sh
   git push origin dev
   ```

   GitHub accepts a push to `main` only when the jobs `check` and
   `benchmark-gate` of the `check` workflow have passed on the commit
   being pushed, so wait until both have passed on the release commit,
   for example with `gh run watch`. The benchmark gate compares the
   release commit with its parent, which has the same code, and with the
   last release, whose budget the release must keep. Then move `main`
   and tag the release:

   ```sh
   git push origin <release-commit>:main
   git tag -a v0.1.0a1 -m "mathconv 0.1.0a1" <release-commit>
   git push origin v0.1.0a1
   ```

   Push the tag last: it triggers publishing, and its commit must
   already be on `main`. Moving `main` also closes the issues that
   the commits of the release fix with a `Fixes #<number>` line.

6. Watch the `wheels` workflow of the tag until `github-release` and
   `npm-publish` finish. Then check that `pip install --pre
   mathconv==0.1.0a1` works in a fresh environment, and that
   `npm view @mathconv/mathconv dist-tags` shows the version under its dist-tag.

7. Start the next development version, naming the version of the next
   release, for example `0.1.0a2`, or `0.1.0` after the last
   pre-release:

   ```sh
   cargo xtask release --next 0.1.0a2
   git push origin dev
   ```

   `dev` then carries `0.1.0a2.dev0`, and `site/engine-release` names
   the tag of the release just published, so the website can follow.

The first release also needs the one-time
[publishing setup](#publishing-setup).

## Releasing the website

The website at [mathconv.dev](https://mathconv.dev/) runs the engine of
one release, named by its tag in `site/engine-release`, so that the
playground and every output on the site match what `pip install
mathconv` installs. The coverage and speed figures come from that
release too. A deployment publishes:

- at `/docs/`, the documentation of that release, read from its tag.
  These are the addresses that the README and the package pages link
  to;
- at `/docs/<version>/`, such as `/docs/0.1.0a4/`, the documentation of
  each release up to that one, each read from its own tag;
- at `/docs/dev/`, the documentation of the deployed commit on `dev`,
  which search engines do not index.

To deploy:

1. After a package release, `cargo xtask release --next` sets
   `site/engine-release` to the new tag. To run the site on another
   release, edit the file by hand and commit it to `dev`.
2. Start the `pages` workflow on `dev`, from the Actions tab or with
   `gh workflow run pages.yml --ref dev`. It builds the site with
   `cargo xtask site` and deploys it to GitHub Pages. The workflow
   refuses other branches, and the `github-pages` environment must allow
   deployments from `dev`.

A fix to the documentation shows at `/docs/dev/` with the next
deployment, and at `/docs/` only with the next release: a release's
documentation is the tree of its tag, which does not change. A
deployment replaces the whole site; to undo one, revert the change on
`dev` and start the workflow again.

## When a release fails

Once any file of a version has been uploaded, PyPI never accepts that
version number again, even if the release is deleted. What to do depends on how far
the tag workflow got.

**A job failed before `publish`.** Nothing is published. If the failure
is in the infrastructure, re-run the failed jobs. If it is in the
code, fix it on `dev` and cut the next version, such as `0.1.0a2`: the
repository's rules forbid deleting or moving a `v*` tag, so the tag of
the failed version stays without a release.

**`publish` failed partway.** Some files are on PyPI and some are not.
Re-run the `publish` job: it uploads the files that are missing and
skips the ones that exist, which are the same files as before. If a file
that is already on PyPI is wrong, treat the version as published, as
below.

**`npm-publish` failed.** PyPI and npm do not depend on each other, so
PyPI may have the version while npm does not. npm accepts a version
number only once, even after it is unpublished. Re-run the job: if npm
already has the version, it publishes nothing. If the failure is in the
package, the next version brings the npm package up to date.

If the failure is in the workflow, a re-run fails the same way, since a
run uses the workflow of the commit that started it. Fix the workflow
on `dev`, then start the `wheels` workflow on `dev` with the tag of the
release:

```sh
gh workflow run wheels.yml --ref dev -f tag=v0.1.0a1
```

Started this way, the workflow runs only `verify` and `npm-publish`.
`verify` reads the npm version and the dist-tag of the tagged tree with
`cargo xtask npm --release v0.1.0a1`. `npm-publish` downloads the npm
package attached to the GitHub Release of the tag, which the run of the
tag built and tested, checks its name and version, and publishes it
under that dist-tag, or nothing if npm already has the version. The
provenance statement links the package to the started run and its
commit on `dev`. The GitHub Release must exist, so if `github-release`
failed as well, create the release first, as described below. The
`npm` environment must allow deployments from `dev`.

**`github-release` failed.** PyPI has the version. Re-run the job. If
the tag workflow cannot be re-run, create the release manually from the
tag with the notes in the `CHANGELOG.md` section and the files from the
workflow run's artifacts.

**The published version is broken.** Do not try to reuse the number.
[Yank](https://pypi.org/help/#yanked) the version on PyPI, so installers
skip it unless it is named exactly, fix the problem on `dev`, and cut
the next version, such as `0.1.0a2` after `0.1.0a1`, or `0.1.1` after
`0.1.0`. Mark the GitHub Release of the broken version as a pre-release
and name the replacement version in its description. On npm, deprecate
the broken version with `npm deprecate @mathconv/mathconv@<npm-version>
"<reason>"`, which makes npm warn whoever installs it.

## Publishing setup

These steps are done once, on GitHub and PyPI:

- On PyPI, register a trusted publisher for the project `mathconv`
  with owner `viktor-shcherb`, repository `mathconv`, workflow
  `wheels.yml` and environment `pypi`. Until the first upload creates
  the project, this is a pending publisher.
- On npmjs.com, in the settings of the package `@mathconv/mathconv`, add a trusted
  publisher for GitHub Actions with organization or user
  `viktor-shcherb`, repository `mathconv`, workflow filename
  `wheels.yml` and environment `npm`, allowed to publish. Then set
  publishing access to require two-factor authentication and disallow
  tokens, which leaves trusted publishing as the only way to publish
  from automation.
- On GitHub, create the environments `pypi` and `npm` in the repository
  settings if they do not exist; the first run of the workflow creates
  them otherwise. Limit the deployments of `npm` to tags matching `v*`
  and the branch `dev`, from which the workflow publishes the npm
  package of an existing release. Adding yourself as a required
  reviewer gives every publication a final confirmation.
- Keep `main` as the default branch of the repository.
- Keep the repository rules: `main` accepts only fast-forward pushes of
  commits on which `check` and `benchmark-gate` have passed, `dev`
  accepts only fast-forward pushes, and `v*` tags cannot be deleted or
  moved.
