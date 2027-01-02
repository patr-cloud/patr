ui = false
disable_mlock = true
api_addr = "http://secrets:8200"
cluster_addr = "https://secrets:8201"

# The API can't renew its token, so it gets one that lasts for a hundred years.
max_lease_ttl = "876000h"

storage "raft" {
	path = "/openbao/file"
	node_id = "secrets"
}

listener "tcp" {
	address = "0.0.0.0:8200"
	tls_disable = true
}

seal "static" {
	current_key_id = "1"
	current_key = "env://PATR_OPENBAO_SEAL_KEY"
}

# Runs once, on the first start.
initialize "patr" {
	request "mount" {
		operation = "update"
		path = "sys/mounts/secret"
		data = {
			type = "kv"
			options = {
				version = "2"
			}
		}
	}

	request "policy" {
		operation = "update"
		path = "sys/policies/acl/patr"
		data = {
			policy = "path \"secret/*\" { capabilities = [\"create\", \"read\", \"update\", \"delete\"] }"
		}
	}

	request "token" {
		operation = "update"
		path = "auth/token/create-orphan"
		data = {
			id = {
				eval_type = "string"
				eval_source = "env"
				env_var = "PATR_OPENBAO_TOKEN"
			}
			policies = ["patr"]
			no_default_policy = true
			ttl = "876000h"
		}
	}
}
