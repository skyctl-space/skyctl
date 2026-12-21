# Secure address: setup for the owner (runbook, 2026-12-21)

For [ADR 0085](../adr/0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md) and [secure-address.md](secure-address.md). Decided 2026-12-21: the box names live under a subdomain of `skyctl.space`, delegated by NS record to a free DNS zone; a serverless function runs the relay. Placeholders only: `<box-zone>` is the subdomain (working name `box.skyctl.space`, to be confirmed), `<ns1>` and `<ns2>` the provider's nameservers. No secret goes in this file or in the repository.

## What is unverified (check each, write the result here)

- Namecheap Advanced DNS accepts NS records on a subdomain host. If not: move the domain's nameservers (this affects the site and the apt repository, think first) or use a separate domain.
- How the provider adds a zone for a delegated subdomain (Cloudflare calls a subdomain zone a partial or subdomain setup and may restrict it to paid plans; unverified for the free tier). If the free tier refuses, name the alternative here before going on.
- What HSTS `skyctl.space` sends (`includeSubDomains`, `preload`): `curl -sI https://skyctl.space | grep -i strict`. A box's plain-http fallback must keep working on `<box-zone>` names.

## 1. The DNS provider account

1. Create the account with a mailbox the project controls, turn on two-factor authentication (an authenticator app or a hardware key), and store the recovery codes offline.
2. Add the zone `<box-zone>` as a zone (the provider's subdomain or partial setup, per its rules). Note the two nameservers it gives: `<ns1>`, `<ns2>`.
3. Create an API token scoped to **only that zone** with DNS edit rights. Never a global key. Give it an expiry you can live with and a note of where it is stored (the function's secret store only).

## 2. Deploy (written by slice H1)

To be filled when H1 lands: the commands, the function's secrets and the rate-limit settings.

## 3. Delegate at Namecheap

1. Namecheap account first: two-factor on, auto-renew on for `skyctl.space`, review the account's activity and sign-in history (left from 2026-12-14).
2. Advanced DNS, add two NS records on the host `<subdomain label>` (for `box.skyctl.space`, the host is `box`), values `<ns1>` and `<ns2>`.
3. Do this **after** the zone exists and answers (step 1), never before.

## 4. Verify

```sh
dig NS <box-zone> +short            # shows <ns1> and <ns2>
dig SOA <box-zone> +short           # answers from the provider
dig @<ns1> <box-zone> SOA +norecurse
```

The same checks run periodically (a scheduled job or the relay's health route, ADR 0085 (c)).

## 5. Later: the Public Suffix List

Publish a `_psl` TXT record under `<box-zone>` as the list's maintainers ask, then open the pull request. The review time is unknown: the launch does not wait for it. Also ask Let's Encrypt for a rate-limit override.

## What NOT to do

- Never leave a dangling NS record: the NS records are removed before the zone is deleted (remove the NS records at Namecheap, wait, then delete the zone). A zone deleted while the NS records stay is the December hijack's failure class.
- Never recreate the zone later under a different account; move it with the NS records changed deliberately.
- Never give the project, an agent or a token your Namecheap login. The token is zone-only.
- Never put the token in the repository, a workflow log or an issue.
