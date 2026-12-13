"""Import the repository sandbox and check the resulting resources in a new process."""

from pathlib import Path
import subprocess
import sys


def run(command):
    result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print(result.stdout, end="", flush=True)
    if "ERROR:" in result.stdout:
        sys.exit("Godot reported an error.")
    return result


def main():
    if len(sys.argv) != 2:
        sys.exit('Usage: python3 scripts/check-godot.py "$GODOT"')
    godot = sys.argv[1]
    project = Path(__file__).resolve().parents[1] / "godot"
    base = [godot, "--headless", "--path", project]
    editor = [*base, "--editor", "--quit-after", "120", "--max-fps", "60"]

    # godotengine/godot#89229: this macOS build defaults to failure on automatic exit.
    legacy = sys.platform == "darwin" and subprocess.check_output(
        [godot, "--version"], text=True
    ).strip() == "4.2.2.stable.official.15073afe3"
    if legacy:
        editor.append("--benchmark")
    result = run(editor)
    if legacy and result.returncode == 1:
        for phase in ("editor_scan_and_import", "Main::cleanup"):
            if f"\t- {phase} :" not in result.stdout:
                sys.exit(f"Godot did not finish {phase}.")
        print("Godot 4.2.2 exited 1 after scan and cleanup. Checking imported resources.")
    else:
        result.check_returncode()

    api = run([*base, "--script", project / "sandbox/api.gd", "--quit-after", "900"])
    api.check_returncode()
    if "KTORY_GODOT_API_OK" not in api.stdout.splitlines():
        sys.exit("Godot sandbox did not complete.")


if __name__ == "__main__":
    main()
