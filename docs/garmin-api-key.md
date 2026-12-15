# Garmin Personal API key

Official links: [Garmin Personal API](https://developer.garmin.com/gc-developer-program/personal/personal-api/), [Garmin's key setup and support article](https://support.garmin.com/en-US/?faq=HfTwLfw1Gn2A7WS1GdAMH8), [FAQ](https://developer.garmin.com/gc-developer-program/personal/personal-faq/), [Swagger](https://developer.garmin.com/gc-developer-program/personal/swagger-docs/), [Garmin Connect Web](https://connect.garmin.com/), [program terms](https://www8.garmin.com/en-US/GARMINCONNECTDEVELOPERPROGRAMAGREEMENT/GARMINCONNECTDEVELOPERPROGRAMAGREEMENT_EN.pdf).

The FAQ describes the Personal API as intended for an individual accessing their own Garmin Connect data, not commercial multi-user applications. A Garmin Connect Web account is required. Garmin does not list a separate device requirement or detailed eligibility checklist in the cited FAQ; actual access can depend on Garmin account and region.

1. Sign in to [Garmin Connect Web](https://connect.garmin.com/). Garmin's support guide currently gives this navigation: **Profile & Account → Settings → Personal API Key**. The page requires a signed-in Garmin Connect Web account.
2. Select **Create Key**, read and accept Garmin's terms, select an expiration period, and choose **Create**.
3. Garmin's current FAQ lists 30, 90, 180 days, or one year. Copy the key immediately: it is displayed once.
4. In a private terminal run `mygarmin init`, choose your timezone and units, and enter the key into the hidden prompt. The CLI requests profile settings to verify access before saving it.
5. macOS and Windows save the key in the OS credential store. Linux and container installs use `MYGARMIN_API_KEY_FILE` pointing to a regular mode-`0600` secret file; set it before `mygarmin init`. The key is never placed in `~/.config/mygarmin/config.json`.

Garmin access tokens expire after 24 hours or when the API key expires. Refresh tokens are not supported; the client exchanges the Personal API key again. The key can expire after its selected interval, and Garmin says it emails a reminder about a week before expiry. To rotate, create a replacement key in Garmin Connect, run `mygarmin auth rotate`, and enter the new key. macOS and Windows replace the OS keychain value; a configured Linux or container secret file is atomically replaced with mode `0600`. Then revoke/delete the old key from the Personal API Key page. Deleting it invalidates related access tokens.

`mygarmin auth logout` removes the local OS credential and preferences; if you supplied a secret file, remove that file yourself. It does not revoke the Garmin key. Revoke or delete the key from the Personal API Key page. Deleting it invalidates related access tokens.

If access fails: check key status/expiry in Garmin Connect; confirm you copied the complete one-time value; check connectivity; rerun `mygarmin auth status`; create a fresh key if the old key was lost or revoked. Never share keys in chat, issue reports, environment dumps, or command arguments.

Garmin's Personal API is distinct from the Garmin Connect Developer Program's business APIs. Use official business access and licensing for a product serving multiple users. See Garmin's [program overview](https://developer.garmin.com/gc-developer-program/overview/) and terms. This project is independent and does not imply Garmin approval.
