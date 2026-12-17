# Sign-in relay

GroupMe only redirects to callback URLs that use HTTPS. A desktop app cannot
serve a trusted HTTPS page on its own, so CrabMe registers this static page as
its callback. [callback.html](public/callback.html) keeps `access_token`, `code`,
`state` and `error`, removes the query from the address bar and opens
`crabme://oauth/callback` with those values. CrabMe then hands the link to the
window that is signing in. The page loads nothing else, stores nothing and
sends the query nowhere.

If the browser's prompt to open CrabMe is dismissed, the page's **Open CrabMe**
button opens the same link. The app never contacts this host. Nothing else in
the repository depends on Firebase.

## Host the relay

Any static HTTPS host works if it:

- serves [public/callback.html](public/callback.html) at a stable URL, such as
  `/oauth/callback`, and passes the query string through unchanged;
- sends the response headers listed in [firebase.json](firebase.json):
  `Cache-Control: no-store`, `Referrer-Policy: no-referrer`,
  `X-Content-Type-Options: nosniff` and the same `Content-Security-Policy`;
- keeps request logging off (see below).

Hosts that cannot set response headers, such as GitHub Pages, lose the
no-store and content security policy protections. Prefer one that can.

The relay's full URL is the callback. Register it exactly, character for
character, at [dev.groupme.com](https://dev.groupme.com/applications), and give
CrabMe the same value as `GROUPME_CALLBACK_URL` or in `.local/callback-url` at
the repository root. It must use HTTPS.

## Example: Firebase Hosting

Firebase Hosting's free Spark plan is enough for this page.

1. Create a Firebase project in the [Firebase console](https://console.firebase.google.com/).
2. Install the CLI with `npm install -g firebase-tools` and run `firebase login`.
   If the CLI is signed in to another Google account, add this one with
   `firebase login:add` and deploy with `--account you@example.com`.
3. In this folder, copy `.firebaserc.example` to `.firebaserc` and set your
   project ID. Do not commit `.firebaserc`.
4. Run `firebase deploy --only hosting`.
5. Open `https://your-project.web.app/oauth/callback?state=test` and check that
   the address bar loses `?state=test` and the browser offers to open CrabMe.

The callback URL is then `https://your-project.web.app/oauth/callback`.

On Windows, `firebase emulators:start` serves the page but drops the custom
headers, so it can't confirm the content security policy. The deployed site
applies them.

## Keep request logs off

**The access token is part of the callback URL that GroupMe redirects to, so
the host receives it in the request line.** Firebase Hosting does not keep
request logs unless you link the project to Cloud Logging. Keep that link off,
and don't add analytics or other scripts to this page.

## Editing the page

The content security policy allows only the page's inline script and style, by
hash. If you edit either, recompute its SHA-256 hash and update
[firebase.json](firebase.json) and your host's configuration. Keep each on a
single line, and keep the file's LF line endings (`.gitattributes` enforces
them), so a checkout can't change the hash. The CrabMe icon is inline SVG, so
it needs no image source in the policy.
