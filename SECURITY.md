# Security policy

Report vulnerabilities privately through GitHub Security Advisories for `geeksambhu/mygarmin`. Do not include Garmin credentials or real health records in reports. If private reporting is unavailable, open an issue with no exploit details and request a private contact channel.

The current preview supports local stdio only. Do not bind it to a network interface or put it behind a public tunnel. Remote authorization is not implemented. Activity responses strip recognized location and device-identifier fields. Interactive installs use the OS credential store; headless installs may use a mode-`0600` secret file.

For local development, use synthetic data. CI must never receive real Garmin credentials.
