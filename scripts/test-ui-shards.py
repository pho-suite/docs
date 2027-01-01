"""Run all UI library tests exactly once in bounded, fresh libtest processes.

Cargo still launches every shard with its normal package cwd and environment.
This is test-process isolation, not a change in product or resource limits.
"""
import collections
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
PACKAGE = "pho-docs-ui-egui"
TARGET = "pho_docs_ui_egui"
SHARD_SIZE = 16
CARGO_TEST = ["cargo", "test", "-p", PACKAGE, "--lib", "--color", "never"]


def checked_stdout(argv):
    return subprocess.run(argv, cwd=ROOT, text=True, stdout=subprocess.PIPE, check=True).stdout


def exact_library():
    metadata = json.loads(checked_stdout(["cargo", "metadata", "--no-deps", "--format-version=1"]))
    packages = [package for package in metadata["packages"] if package["name"] == PACKAGE]
    if len(packages) != 1:
        raise ValueError("expected exactly one UI package")
    package = packages[0]
    # ui-check.sh separately executes UI doctests. Do not silently omit a
    # future integration/bin/example/bench target: fail closed until that
    # new target is explicitly added to the ordinary Cargo test invocation.
    runnable = [target for target in package["targets"] if target["test"] or target["doctest"]]
    if (
        len(runnable) != 1
        or runnable[0]["name"] != TARGET
        or runnable[0]["kind"] != ["lib"]
        or not runnable[0]["test"]
        or not runnable[0]["doctest"]
    ):
        raise ValueError("UI test targets changed; update the explicit test invocations before proceeding")

    artifacts = set()
    for line in checked_stdout(CARGO_TEST + ["--no-run", "--message-format=json"]).splitlines():
        row = json.loads(line)
        if (
            row.get("reason") == "compiler-artifact"
            and row.get("package_id") == package["id"]
            and row.get("target", {}).get("name") == TARGET
            and row.get("target", {}).get("kind") == ["lib"]
            and row.get("profile", {}).get("test") is True
            and row.get("executable")
        ):
            artifacts.add(pathlib.Path(row["executable"]).resolve())
    if len(artifacts) != 1:
        raise ValueError(f"expected one exact Cargo UI test executable, got {len(artifacts)}")
    binary = artifacts.pop()
    if not binary.is_file():
        raise ValueError("Cargo UI test executable is missing")
    return binary


def parse_listing(output):
    result = []
    for line in output.splitlines():
        if not line.endswith(": test"):
            # No benchmarks currently exist. Never silently discard future
            # libtest inventory lines or unsupported harness output.
            raise ValueError(f"unexpected UI test inventory line: {line!r}")
        name = line.removesuffix(": test")
        if not name or name.startswith("-") or any(c.isspace() for c in name):
            raise ValueError(f"unexpected UI test name: {name!r}")
        result.append(name)
    if len(set(result)) != len(result):
        raise ValueError("duplicate UI test inventory name")
    return sorted(result)


def listing(binary, *filters, ignored=False):
    argv = [str(binary), "--list", "--format", "terse"]
    if ignored:
        argv.append("--ignored")
    if filters:
        argv.extend(["--exact", *filters])
    return parse_listing(checked_stdout(argv))


def plan(binary):
    names = listing(binary)
    ignored = set(listing(binary, ignored=True))
    if not names or not ignored.issubset(names):
        raise ValueError("invalid UI test/ignored inventory")
    # Check the actual Cargo invocation agrees with the discovered binary.
    cargo_list = CARGO_TEST + ["--", "--list", "--format", "terse"]
    if parse_listing(checked_stdout(cargo_list)) != names:
        raise ValueError("Cargo test inventory differs from exact executable")
    if set(parse_listing(checked_stdout(cargo_list + ["--ignored"]))) != ignored:
        raise ValueError("Cargo ignored inventory differs from exact executable")

    groups = [names[index:index + SHARD_SIZE] for index in range(0, len(names), SHARD_SIZE)]
    all_names = []
    all_ignored = []
    # Validate the complete disjoint partition with this toolchain's real
    # libtest filters before executing any shard. Multiple exact filters must
    # select exactly the provided names, including designated native ignores.
    for group in groups:
        actual = listing(binary, *group)
        actual_ignored = listing(binary, *group, ignored=True)
        if actual != group or set(actual_ignored) != set(group) & ignored:
            raise ValueError("libtest exact shard/filter inventory mismatch")
        all_names.extend(actual)
        all_ignored.extend(actual_ignored)
    if collections.Counter(all_names) != collections.Counter(names):
        raise ValueError("UI test inventory partition is not exact")
    if collections.Counter(all_ignored) != collections.Counter(ignored):
        raise ValueError("UI ignored inventory partition is not exact")
    return names, ignored, groups


RESULT = re.compile(r"^test (.+?) \.\.\. (ok|FAILED|ignored(?:, .*)?)$")
SUMMARY = re.compile(
    r"^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; "
    r"(\d+) measured; (\d+) filtered out; finished in [^\n]+$",
    re.MULTILINE,
)
RUNNING = re.compile(r"^running (\d+) tests?$", re.MULTILINE)


def verify_run(output, group, ignored, total, returncode):
    # Per-test receipts appear before failure details (which may themselves
    # contain arbitrary captured test stdout). Do not count those as tests.
    prefix = output.split("\nfailures:\n", 1)[0]
    receipts = {}
    for line in prefix.splitlines():
        match = RESULT.fullmatch(line)
        if match is None:
            continue
        name, status = match.groups()
        if name not in group and name.endswith(" - should panic"):
            name = name.removesuffix(" - should panic")
        if name not in group or name in receipts:
            raise ValueError(f"unexpected or duplicate UI test result: {name!r}")
        receipts[name] = "ignored" if status.startswith("ignored") else status
    if set(receipts) != set(group):
        raise ValueError("missing per-test UI results; no retry or coverage claim")
    if {name for name, status in receipts.items() if status == "ignored"} != set(group) & ignored:
        raise ValueError("actual UI ignored tests differ from designated inventory")
    running = RUNNING.findall(output)
    summaries = SUMMARY.findall(output)
    if running != [str(len(group))] or len(summaries) != 1:
        raise ValueError("missing or ambiguous actual libtest summary")
    outcome, passed, failed, skipped, measured, filtered = summaries[0]
    counts = collections.Counter(receipts.values())
    if (
        [int(passed), int(failed), int(skipped), int(measured), int(filtered)]
        != [counts["ok"], counts["FAILED"], counts["ignored"], 0, total - len(group)]
        or (outcome == "ok") != (counts["FAILED"] == 0)
        or (returncode == 0) != (outcome == "ok")
    ):
        raise ValueError("actual libtest summary disagrees with per-test results")
    return receipts


def main():
    binary = exact_library()
    names, ignored, groups = plan(binary)
    print(f"UI test inventory: {len(names)} total, {len(ignored)} ignored, {len(groups)} shards (max {SHARD_SIZE})", flush=True)
    seen = {}
    errors = []
    for index, group in enumerate(groups, 1):
        print(f"UI shard {index}/{len(groups)} ({len(group)} tests)", flush=True)
        # No --test-threads override: preserve ordinary libtest parallelism
        # within each bounded fresh process, including adversarial tests.
        run = subprocess.run(
            CARGO_TEST + ["--", "--format", "pretty", "--exact", *group],
            cwd=ROOT, text=True, stdout=subprocess.PIPE,
        )
        print(run.stdout, end="", flush=True)
        try:
            results = verify_run(run.stdout, group, ignored, len(names), run.returncode)
            if seen.keys() & results.keys():
                raise ValueError("a UI test ran more than once")
            seen.update(results)
            if run.returncode != 0:
                errors.append(f"shard {index} reported actual test failure")
        except ValueError as error:
            errors.append(f"shard {index}: {error}")
        # Continue the prevalidated remaining shards once even after failure.
        # Never rerun a failed shard or report success from a partial suite.
    counts = collections.Counter(seen.values())
    if set(seen) != set(names):
        errors.append("aggregate UI result coverage is incomplete")
    if {name for name, status in seen.items() if status == "ignored"} != ignored:
        errors.append("aggregate UI ignored coverage differs from inventory")
    print(f"UI aggregate: {counts['ok']} passed; {counts['FAILED']} failed; {counts['ignored']} ignored; {len(seen)}/{len(names)} exact result names", flush=True)
    if errors:
        for error in errors:
            print(f"UI shard gate: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"UI shard gate: {error}", file=sys.stderr)
        sys.exit(1)
