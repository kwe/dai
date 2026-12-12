# Dai

Dai is a single pane of glass over your GitHub repositories: what is deployed where, which workflows are running, and where each patch or deploy is in its pipeline. It is a [Laravel for Rust](https://laravel.com/rust/docs) app with an Inertia, React and Tailwind front end, and its dashboard comes in four switchable designs (Table, Board, Orbit and Overview).

## Demo data or live data

Out of the box Dai shows a seeded demo fleet of fifty apps, and anyone who can reach it can look around. Once you configure a GitHub App (below), Dai switches to live data: every repository the app is installed on becomes an app on the dashboard, people sign in with GitHub, and **Start a run** dispatches real workflows. The demo fleet stays in the database and comes back if you remove the GitHub settings.

## Running it locally

```sh
cp .env.example .env
laravel key:generate
laravel migrate --seed
npm install && npm run dev   # in one terminal
laravel serve                # in another
```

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
| Webhook › Active | Leave off for polling, or enable the optional webhook below |

Repository permissions:

| Permission | Access | Why |
| --- | --- | --- |
| Actions | Read and write | List workflow runs and jobs, start and cancel runs |
| Contents | Read-only | Read releases |
| Deployments | Read-only | Find what is live in the production environment |
| Metadata | Read-only | Required by GitHub |

Account permissions: **Email addresses: Read-only** (optional; without it Dai uses your GitHub noreply address).

Under **Where can this GitHub App be installed?**, pick **Only on this account**, then **Create GitHub App**.

### 2. Collect its credentials

On the app's settings page:

1. Note the **App ID**.
2. Note the **Client ID**, then **Generate a new client secret** and copy it.
3. Under **Private keys**, **Generate a private key**. GitHub downloads a `.pem` file. Keep it outside the repository.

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

- **Apps** are the installation's repositories (archived ones are skipped). What's live is the newest *successful* deployment to `GITHUB_PRODUCTION_ENVIRONMENT`; the version shown is the latest release tag only when it resolves to that deployment's SHA. Otherwise Dai shows the deployed short SHA.
- A repository GitHub won't answer for (a missing permission, an outage) is skipped and keeps its last known state; the rest of the sync carries on.
- **The run in flight** is the newest workflow run that hasn't finished. If none is running and the newest run on the default branch failed, that failure stays on the board until a later run passes.
- **Kind**: runs of a workflow whose file name contains `patch`, or started by Dependabot or Renovate, are patches; `redeploy` in the file name means a redeploy; everything else is a deploy.
- **Stage** comes from the name of the job the run is on: `approv`/`review` → Approval, `prod`/`release`/`publish` → Production, `stag`/`preview` → Staging, `test`/`ci`/`lint`/`check` → Test, anything else → Build. A run waiting on an environment's required reviewers is shown as waiting for approval.

## Starting runs

**Start a run** dispatches `GITHUB_PATCH_WORKFLOW` for a patch and `GITHUB_DEPLOY_WORKFLOW` for a deploy or redeploy, on the ref you chose (the default branch when you leave it empty). The workflow needs a `workflow_dispatch` trigger. Dai checks the workflow file at the selected ref before dispatch. Declare all four standard inputs. Dai refuses incompatible workflows and never retries by dropping options. For redeploys also declare the optional string input shown below.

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
      deployment_sha:
        type: string
        required: false
```

The deploy workflow must honour the requested target and approval policy. Protect production using GitHub environments. For a redeploy, use the supplied full `deployment_sha` to look up the immutable artifact from that deployment, and fail if it is absent. The workflow definition runs on the default branch. Its branch head is **not** the revision to deploy.

Replacing an active run requires confirmation of that specific run. Dai submits the new workflow before requesting cancellation of the old one. Configure GitHub concurrency groups to avoid overlapping deployments. If GitHub cannot confirm a dispatch, check the Actions tab before retrying.

## Development

- Tests: `cargo test` (GitHub is faked; `tests/fixtures/github-app.pem` is a throwaway key used only by the tests)
- Lint: `cargo clippy --all-targets`, `npm run check`
- Types: `npm run types:check`

## License

MIT

## Repository settings and deployment history

Run `laravel migrate` before updating the scheduler. Optionally add `.github/dai.yml` on a managed repository's default branch. Omitted fields keep the global workflow names and automatic job classification.

```yaml
name: Payments
workflows:
  patch: patch.yml
  deploy: deploy.yml
  rollback: rollback.yml
environments: [development, staging, production]
production:
  requires_approval: true
  health_url: https://example.com/health
stages:
  build: build-image
  production: promote
```

Dai reads up to eight named environments plus the configured production environment. Exact job names override the stage heuristics. The Table view links differing revisions to GitHub Compare for commits and dependency file changes. Recent workflows show the last ten runs, approximate elapsed time from run start to GitHub's last update, failing jobs or steps and links to the original logs. GitHub retains the logs.

Set a rollback workflow only when it accepts the redeploy inputs and deploys the supplied immutable revision. Dai proposes the previous distinct successful production revision from the latest ten deployments, including successes later marked inactive. It verifies the revision again after confirmation and requests approval. GitHub environment rules must enforce the gate. No rollback is offered without a verified candidate. The health link opens in the operator's browser.

## Rollouts and audit history

Apply migrations and run the scheduler with a shared cache. In live mode select writable idle repositories in Table, choose **Run selected**, then set the canary count and group size (maximum 20). The preview lists the first group. Zero canaries starts with a normal group. Groups use each repository's default branch unless a ref was explicitly requested.

The scheduler starts a group after syncing. It checks stored access again, and requires every run in the preceding group to have a confirmed GitHub success before continuing. A failure, cancellation, lost run ID, busy target or dispatch error stops further groups. Already dispatched runs continue. If the process crashes during dispatch the batch stays in the dispatching state to prevent duplicate submissions. Check GitHub and reselect only outstanding targets.

Table shows your ten latest batches and up to 100 recent dispatch attempts across repositories you can see, with operator, time, submitted options, replacement and GitHub run IDs. This records Dai requests. GitHub remains the source for operations performed directly on GitHub. Access is refreshed at sign-in.

## Optional event and health feeds

Apply the migrations. Both feeds require live mode, HTTPS and separate secrets. Leave the settings unset to keep using scheduled sync on its own.

### GitHub events

Set `GITHUB_WEBHOOK_SECRET` and the same secret in the GitHub App. Select JSON delivery to `APP_URL/api/github/webhook`. Subscribe to workflow runs, workflow jobs, deployments, deployment statuses, releases and pushes. Configure an asynchronous queue, a shared cache and a running `laravel queue:work` worker. Run the first sync before enabling events.

Dai verifies the raw payload with HMAC-SHA256, deduplicates deliveries for a day and queues a refresh for a known repository and installation. The worker reads authoritative data from GitHub. Keep the minute scheduler for newly added repositories, missed events, reconciliation and rollout progression. Open dashboards refresh their data every 30 seconds.

### AWS health

Deploy [health.py](integrations/health.py) on a Python 3.12+ AWS Lambda runtime with handler `health.handler`, a 30-second timeout and network access to Dai and the monitored endpoint. Set `DAI_URL` to the HTTPS origin and configure a distinct `DAI_HEALTH_SECRET` on Lambda and Dai. Give the collector role CloudWatch DescribeAlarms and GetMetricStatistics permissions, plus standard Lambda logging. Use trusted EventBridge Scheduler input, one schedule per repository, for example every five minutes.

```json
{
  "repo": "example/payments",
  "health_url": "https://payments.example.com/health",
  "alarms": ["payments-errors"],
  "metrics": [{
    "namespace": "AWS/Lambda",
    "name": "Duration",
    "dimensions": {"FunctionName": "payments"},
    "label": "Average duration"
  }]
}
```

Health URL, alarms and metrics are optional. Only the operator-configured Lambda targets are probed. A repository's health link is for manual inspection. The collector sends the latest available one-minute average in the last ten minutes, the alarm states and the HTTP check result to `/api/health/readings`. Dai verifies the signature, rejects readings more than five minutes from its clock and displays readings older than ten minutes as stale. Readings are informational and do not trigger deployments. Test the collector locally with `python3 -B -m unittest discover -s integrations`.
