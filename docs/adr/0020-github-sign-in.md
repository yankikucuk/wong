# 0020: GitHub sign-in for live folders

Date: 2026-11-13
Status: accepted (project decision 42)

The owner asked that GitHub live folders can show private repositories
after signing in. Three ways were offered; the owner chose a GitHub App
with the device flow.

- **GitHub App, not OAuth App.** A GitHub App asks for exact permissions:
  Issues, Pull requests and Metadata, read-only. It sees only the
  repositories the user installs it on (Settings offers Choose
  Repositories…). A classic OAuth App would need the broad `repo` scope,
  which includes writing.
- **Device flow.** Settings > Privacy > GitHub > Sign In asks GitHub for a
  code, shows it, and Copy Code and Open GitHub opens
  github.com/login/device in a wong tab with the code on the clipboard.
  wong polls GitHub at the interval it gives (slowing down when told)
  until the user approves, denies, cancels or the code expires. No client
  secret is involved, so none ships with wong.
- **No expiring tokens.** The App is set to opt out of user token expiry:
  refreshing a token needs the client secret, which a desktop app cannot
  keep secret. Sign Out forgets the token; revoking it on GitHub is a
  link to GitHub's authorized-apps page (revoking through the API also
  needs the secret).
- **Where the token goes.** The macOS Keychain (`security-framework`),
  never the settings file; only the user name is stored there, for the
  Settings line. The token is sent only as the Authorization header of
  live folders' requests to api.github.com and of the one /user request
  after signing in.
- **Same request rules.** wong's own requests now share `own_requests.rs`:
  an ephemeral session with no cookies, cache or stored credentials,
  https only before and after redirects, at most 2 MB.
- **Not configured yet.** The App's client id (`github_auth::CLIENT_ID`)
  is empty until the owner registers the App; until then Settings says
  sign-in is not set up and live folders work without it.
