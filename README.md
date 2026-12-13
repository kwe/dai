# Dai

Dai is a single pane of glass over your GitHub repositories: what is deployed where, which workflows are running, and where each patch or deploy is in its pipeline. It is a [Laravel for Rust](https://laravel.com/rust/docs) app with an Inertia, React and Tailwind front end, and its dashboard comes in four switchable designs (Table, Board, Orbit and Overview).

## Screenshots

All four designs, showing the demo fleet (no GitHub App configured). Switch between them from the **Design** pill in the bottom-left corner.

**Table**: every app with its status, stage, current job and step, and the selected app's pipeline.

![Table design](docs/screenshots/table.png)

**Start a run**: pick what to run and how far it goes, for one app or several.

![Start a run panel](docs/screenshots/start-run.png)

**Board**: apps grouped by the stage their run is on.

![Board design](docs/screenshots/board.png)

**Orbit**: the fleet as rings, one per stage, with what needs you on the right.

![Orbit design](docs/screenshots/orbit.png)

**Overview**: a calm summary of what is on track and what is waiting on you.

![Overview design](docs/screenshots/overview.png)

## Demo data or live data

Out of the box Dai shows a seeded demo fleet of fifty apps, and anyone who can reach it can look around. Once you configure a GitHub App (below), Dai switches to live data: every repository the app is installed on becomes an app on the dashboard, people sign in with GitHub, and **Start a run** dispatches real workflows. The demo fleet stays in the database and comes back if you remove the GitHub settings.

## Running it locally

```sh
cp .env.example .env
laravel key:generate
laravel migrate --seed
npm install
npm run dev   # starts the Rust server, the queue worker and Vite together
```

Without the `laravel` CLI, use `cargo run --` in its place (for example `cargo run -- migrate --seed`).

Open http://localhost:8000.

## Connecting GitHub

### 1. Create the GitHub App

Open **GitHub › Settings › Developer settings › GitHub Apps › New GitHub App** (for an organization, use the organization's settings instead) and fill in:

| Setting | Value |
| --- | --- |
| GitHub App name | Anything, e.g. `Dai (kwe)` |
| Homepage URL | Your `APP_URL`, e.g. `http://localhost:8000` |
| Callback URL | `APP_URL` + `/auth/github/callback`, e.g. `http://localhost:8000/auth/github/callback` |
| Expire user authorization tokens | Leave on |
| Request user authorization (OAuth) during installation | Leave off |
| Webhook › Active | Turn **off** (Dai polls GitHub, so it needs no public URL) |

Repository permissions:

| Permission | Access | Why |
| --- | --- | --- |
| Actions | Read and write | List workflow runs and jobs, read job logs, start and cancel runs |
| Contents | Read-only | Read releases |
| Dependabot alerts | Read-only | Optional: show the alert behind a failed Dependabot security update |
| Deployments | Read-only | Find what is live in the production environment |
| Metadata | Read-only | Required by GitHub |

Without **Dependabot alerts**, a failed Dependabot security update still says why it failed (Dai reads that from the job log), but not which alert it was for. To add the permission to an app you already made, change it under the app's **Permissions & events**, then accept it on each installation: GitHub emails the account owner, and **Settings › Applications › Installed GitHub Apps ›** your app **› Configure** shows a request to review and accept.

Account permissions: **Email addresses: Read-only** (optional; without it Dai uses your GitHub noreply address).

Under **Where can this GitHub App be installed?**, pick **Only on this account**, then **Create GitHub App**.

### 2. Collect its credentials

On the app's settings page:

1. On **General**, note the **App ID** and the **Client ID**.
2. In the left sidebar, open **Credentials › Client secrets**, generate a new client secret and copy it. GitHub shows it only once.
3. Still under **Credentials**, open **Key pairs** and click **New key**. GitHub downloads a `.pem` file. Keep it outside the repository.

GitHub moved secrets and private keys off the General page onto the Credentials tab in late 2026, so older guides that say to scroll down General are out of date.

### 3. Install it

Choose **Install App** in the sidebar, install it on your account or organization, and pick the repositories Dai should show.

### 4. Configure Dai

Add these to `.env`:

```ini
GITHUB_APP_ID=123456
GITHUB_APP_PRIVATE_KEY_PATH=/absolute/path/to/your-app.private-key.pem
GITHUB_CLIENT_ID=Iv23li...
GITHUB_CLIENT_SECRET=...

# Optional, with their defaults:
GITHUB_PATCH_WORKFLOW=patch.yml
GITHUB_DEPLOY_WORKFLOW=deploy.yml
GITHUB_PRODUCTION_ENVIRONMENT=production
```

On a host where a key file is awkward, set `GITHUB_APP_PRIVATE_KEY` to the PEM contents instead, with newlines written as `\n`.

Dai goes live only when all four required variables are set, so live repositories are never shown without sign-in.

### 5. Sync

```sh
laravel github:sync      # sync once now
laravel schedule:work    # keep syncing every minute while you develop
```

In production, run the scheduler from cron (`* * * * * cd /path/to/dai && ./dai schedule:run`). Dai reads GitHub with ETags, so most unchanged responses don't count against the rate limit; each repository still costs a few requests a minute, so very large fleets may want a slower schedule.

Then open the dashboard and **Sign in with GitHub**. Anyone whose GitHub account can see a repository the app is installed on may sign in. They see only the repositories they can see on GitHub, and can start or cancel runs only where they can push. Everyone else is turned away. Access is read at sign-in and sign-ins aren't remembered, so a change on GitHub (including a repository newly added to the app) shows up at the next sign-in.

Keep the app installable **only on your account**: anyone who installs a public GitHub App on their own account could sign in to see their own repositories through your Dai.

## How GitHub maps onto the dashboard

- **Apps** are the installation's repositories (archived ones are skipped). What's live is the newest *successful* deployment to `GITHUB_PRODUCTION_ENVIRONMENT`; the version shown is the latest release's tag, or that deployment's short SHA.
- A repository GitHub won't answer for (a missing permission, an outage) is skipped and keeps its last known state; the rest of the sync carries on.
- **The run in flight** is the newest workflow run that hasn't finished. If none is running and the newest run on the default branch failed, that failure stays on the board until a later run passes.
- **Kind**: runs of a workflow whose file name contains `patch`, or started by Dependabot or Renovate, are patches; `redeploy` in the file name means a redeploy; everything else is a deploy.
- **Stage** comes from the name of the job the run is on: `approv`/`review` → Approval, `prod`/`release`/`publish` → Production, `stag`/`preview` → Staging, `test`/`ci`/`lint`/`check` → Test, anything else → Build. A run waiting on an environment's required reviewers is shown as waiting for approval.

## Starting runs

**Start a run** dispatches `GITHUB_PATCH_WORKFLOW` for a patch and `GITHUB_DEPLOY_WORKFLOW` for a deploy or redeploy, on the ref you chose (the default branch when you leave it empty). The workflow needs a `workflow_dispatch` trigger. Dai sends the run's options as inputs when the workflow declares them, and dispatches without inputs when it doesn't:

```yaml
on:
  workflow_dispatch:
    inputs:
      kind:
        type: choice
        options: [patch, deploy, redeploy]
      target:
        type: choice
        options: [pull_request, staging, production]
      auto_merge:
        type: boolean
      requires_approval:
        type: boolean
```

Starting a run for a single app that already has one in flight cancels that run on GitHub first.

## Development

- Tests: `cargo test` (GitHub is faked; `tests/fixtures/github-app.pem` is a throwaway key used only by the tests)
- Lint: `cargo clippy --all-targets`, `npm run check`
- Types: `npm run types:check`

## License

MIT
