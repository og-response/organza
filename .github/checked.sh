# The name of the files here, for the workflow of the first argument, and on main whether a pull request has passed it
# with these very files. A squash of a pull request that was up to date gives main no others, so it need not check them
# again. It does with new dependencies, as pull requests build with the caches of main.
set -eu
name=checked-$1-$(git rev-parse 'HEAD^{tree}')
echo "name=$name" >> "$GITHUB_OUTPUT"
[ "$GITHUB_EVENT_NAME" = push ] || exit 0
if git diff --name-only HEAD^ HEAD | grep -E '(^|/)Cargo\.(toml|lock)$|^\.cargo/|^\.github/workflows/'; then
  exit 0
fi
found=$(gh api "repos/$GITHUB_REPOSITORY/actions/artifacts?name=$name" --jq '[.artifacts[] | select(.expired | not)] | length' || echo 0)
echo "$name: $found"
if [ "$found" -gt 0 ]; then echo same=true >> "$GITHUB_OUTPUT"; fi
