# Sign-in relay

GroupMe only redirects to callback URLs that use HTTPS. A desktop app cannot
serve a trusted HTTPS page on its own, so CrabMe registers this static page as
its callback. [callback.html](public/callback.html) keeps `access_token`, `code`,
`state` and `error`, removes the query from the address bar and opens
`crabme://oauth/callback` with those values. CrabMe then hands the link to the
window that is signing in. The page loads nothing else, stores nothing and
sends the query nowhere.

The app never contacts this host. Nothing else in the repository depends on
Firebase.

## Deploy to Firebase Hosting

1. Create a Firebase project in the [Firebase console](https://console.firebase.google.com/).
2. Install the CLI with `npm install -g firebase-tools` and run `firebase login`.
3. In this folder, copy `.firebaserc.example` to `.firebaserc` and set your project ID.
   Do not commit `.firebaserc`.
4. Run `firebase deploy --only hosting`.
5. Open `https://<project-id>.web.app/oauth/callback?state=test` and check that
   the address bar loses `?state=test` and the browser offers to open CrabMe.

The callback URL is `https://<project-id>.web.app/oauth/callback`. Register it
exactly at [dev.groupme.com](https://dev.groupme.com/applications) and give the
same value to CrabMe as `GROUPME_CALLBACK_URL` or in `.local/callback-url`.

## Keep request logs off

**The access token is part of the callback URL that GroupMe redirects to, so
the host receives it in the request line.** Firebase Hosting does not keep
request logs unless you link the project to Cloud Logging. Keep that link off,
and don't add analytics or other scripts to this page.

## Other hosts

Any static HTTPS host works if it serves `public/callback.html` at
`/oauth/callback` (query string unchanged) with the headers in
[firebase.json](firebase.json): `Cache-Control: no-store`,
`Referrer-Policy: no-referrer`, `X-Content-Type-Options: nosniff` and the same
Content-Security-Policy. The policy allows only the page's inline script and
style by hash. If you edit either, recompute its SHA-256 hash and update the
policy. Keep each one on a single line, so line endings can't change the hash.
