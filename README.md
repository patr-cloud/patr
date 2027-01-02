<center>
    <h1>Patr</h1>
    <a href="https://deepwiki.com/patr-cloud/patr"><img src="https://deepwiki.com/badge.svg" alt="Ask DeepWiki"></a>
    <img src="https://img.shields.io/github/languages/top/patr-cloud/patr" alt="Top Language">
</center>

**Run your own PaaS within your cloud**

Patr sits between your team and your servers. You connect your machines and decide who can do what. Your developers deploy, update and debug their own services, from the dashboard, the CLI or their coding agent.

[Quickstart](#quickstart) · [Self-hosting guide](./assets/self-hosted/README.md) · [CLI](./cli/README.md) · [Website](https://patr.cloud)

![Deployments in Patr](./assets/readme/deployments.png)

<details>
<summary>More screenshots</summary>

**Live logs for every deployment**

![Live logs of a deployment](./assets/readme/logs.png)

**Live metrics, with nothing to set up**

![Live metrics of a deployment](./assets/readme/metrics.png)

**A role that can ship and restart deployments, and nothing else**

![Creating a role](./assets/readme/roles.png)

**A service account for CI that can only touch two staging deployments**

![Creating a service account](./assets/readme/service-account.png)

**An API token that only works from one network, until a date you pick**

![Creating an API token](./assets/readme/api-token.png)

</details>

## Is Patr for you?

**Yes, if:**

- You're a startup or a growing company that runs its own servers and clusters
- Your deploys live in SSH sessions, Nginx configs or one person's head
- You want teammates to ship without giving them server access

**Probably not, if:**

- You have one server and one app (Coolify or Kamal is less to run)
- You don't want to own any servers (try Render or Railway)
- You have a platform team that's happy with its current setup

## How it works

```mermaid
flowchart LR
    team["Your team<br/>dashboard, CLI,<br/>coding agent"] --> patr["Patr<br/>decides who can do what"]
    subgraph infra["Your infrastructure"]
        a["prod-1<br/>runner"]
        b["prod-2<br/>runner"]
        c["staging<br/>runner"]
    end
    patr <--> a
    patr <--> b
    patr <--> c
```

1. **Connect your machines.** One command puts a runner on each. It connects out to Patr, so nothing has to reach in.
2. **Decide who can do what.** Give each person and each CI job a role on exactly the deployments, secrets and machines they need.
3. **Your team deploys.** They ship an image from the dashboard, the CLI, a file in the repo or their coding agent. They never log in to a server.

## Who can do what

| You want                                                 | In Patr                                                         |
| -------------------------------------------------------- | --------------------------------------------------------------- |
| A developer to deploy their own service and nothing else | A role on that one deployment                                   |
| A contractor to read logs but change nothing             | A viewer role                                                   |
| CI to ship new versions                                  | A service account that can only update the deployments you pick |
| A token that only works from your office, until Friday   | An API token with an IP allow-list and an expiry                |

28 roles come built in, and you can define your own. Single sign-on, projects and teams included upon request.

## Quickstart

You need a Linux server with Docker for Patr, with a domain that points to it and ports 80 and 443 open. A small one is enough: a fresh install idles at a few hundred megabytes of memory.

1. Install Patr. It asks for your domain and an admin account.

   ```sh
   curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/self-hosted/install.sh | sh
   ```

2. Log in at your domain and open **Runners → New Runner**. Run the commands it shows on each machine you want to deploy to.
3. Open **Deployments → New Deployment**, pick a runner and an image such as `nginx`, and watch it start.

Stuck, or want a hand setting it up? Email [support@patr.cloud](mailto:support@patr.cloud) and we'll help you through it. Free of cost during the early beta.

# Using the CLI

To manage Patr resources from your terminal, install the CLI:

```sh
curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/cli/install.sh | sh
```

See [cli/README.md](./cli/README.md) for channels, upgrade, and uninstall instructions.

## From a coding agent

The repo ships a skill that lets an AI coding agent run the CLI for you: it installs the CLI, walks you through logging in, keeps it up to date, and knows the commands. In Claude Code:

```
/plugin marketplace add https://raw.githubusercontent.com/patr-cloud/patr/develop/.claude-plugin/marketplace.json
/plugin install patr@patr-cloud
```

For any other agent, and for updates, see [cli/README.md](./cli/README.md#use-it-from-a-coding-agent).

## What's in it

|                                                                        | Status                                       |
| ---------------------------------------------------------------------- | -------------------------------------------- |
| Linux servers and VMs with Docker, as many as you have                 | Stable                                       |
| Kubernetes clusters                                                    | Upcoming                                     |
| Any container image, from Docker Hub, a private registry or Patr's own | Stable                                       |
| Environment variables, secrets, config files and volumes               | Stable                                       |
| Live logs, CPU and memory for every deployment                         | Stable                                       |
| Health checks, replicas, and a redeploy when a new image is pushed     | Beta                                         |
| Roles, service accounts and scoped API tokens                          | Stable                                       |
| Single sign-on, projects and teams                                     | Upon request                                 |
| A public HTTPS URL for a deployment                                    | Patr Cloud now, self-hosted coming           |
| Builds from source, and ports other than HTTP                          | Not yet. Open an issue if you want to see it |

## Ways to run it

|                 | Who runs Patr                                    | Availability                                                                |
| --------------- | ------------------------------------------------ | --------------------------------------------------------------------------- |
| **Self-hosted** | You, on your own server. It's free.              | Now, with the [quickstart](#quickstart)                                     |
| **Patr Cloud**  | We do. You bring only the machines to deploy to. | Invite-only during the beta. [Ask for an invite](mailto:support@patr.cloud) |

## How it compares

|                           | Pick it if                                                                                                           | Pick Patr if                                                                                          |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| **Coolify, Dokploy**      | You have a few servers and a small group who all manage them. They also build from Git and have one-click databases. | You want to scale to a larger fleet of machines, and not everyone should be able to touch everything. |
| **Kamal**                 | You have one app to deploy from a laptop or CI, and want nothing extra to run.                                       | You have many apps and people, and want one place to see them all.                                    |
| **Kubernetes on its own** | You have the people to run it.                                                                                       | You want your developers deploying without learning it.                                               |

## Status

Patr is in beta, and it runs production workloads every day. The runner keeps each machine matched to what you asked for, and your deployments keep running even if Patr itself is offline. Some things still change between [releases](https://github.com/patr-cloud/patr/releases).

## More

- [Self-hosting guide](./assets/self-hosted/README.md): upgrades, backups and how to manage
- [CLI](./cli/README.md): install it, or let a coding agent run it for you
- [Architecture](./ARCHITECTURE.md) and [contributing](./CONTRIBUTING.md)
- [Security](./SECURITY.md): how to report a vulnerability
- [License](./LICENSE)
