# Trunk-based development

[Offline index](README.md) · [Glint workflow](../../development/git-conventions.md#before-editing)

## Integration model

The team shares a single integration branch and keeps it buildable. Integrate small, tested increments frequently so conflicting assumptions emerge quickly. Very small teams may work directly on the trunk. Other teams use brief review branches and automated checks. Glint uses the latter after initialization.

## Splitting a change

For a video trim feature, one increment might validate a clip range, another might expose the handles in CPUI, and a third might connect export. Each increment should be testable independently and leave the existing application usable. Keep incomplete paths out of the user interface until ready. A feature flag can help if the team needs to integrate unfinished work.

1. Inspect the current checkout and choose a focused task. Start from a known integration point.
2. Keep the branch short-lived. Aim to integrate in hours or a day or two. Split work that would otherwise wait for a large feature to finish.
3. Run the affected tests and seek review promptly. Reconcile changes from the trunk when necessary and authorized. Recheck the combined result.
4. After integration, verify the result before considering branch or worktree cleanup. Never remove a worktree that contains unreviewed work.

The guidance on frequent integration confers no authority to commit, push, merge, rebase, or delete work. Follow the [agent authorization rules](../../development/git-conventions.md#agent-authorization-and-review).

Upstream sources — [Trunk-Based Development](https://trunkbaseddevelopment.com/) and [Short-Lived Feature Branches](https://trunkbaseddevelopment.com/short-lived-feature-branches/).
