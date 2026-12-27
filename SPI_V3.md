# Guidance add-on SPI v3

This document specifies the v3 JSONL contract under development. The existing
released integrations use v2; v3 is not a claim that hosts or providers have
already been migrated. The host chooses the candidate pool and owns selection,
constraints and rendering. Providers return structured guidance about admitted
candidates, not final rankings or rendered host messages.

The lifecycle schema is [`guidance-addon-spi-v3.schema.json`](schemas/guidance-addon-spi-v3.schema.json).
The [describe](schemas/guidance-describe-v3.schema.json) and
[manifest](schemas/guidance-manifest-v3.schema.json) schemas provide focused
handshake views. Schema validation is structural: host-specific identity,
group, session and trust checks remain mandatory.

## Lifecycle

The `guidance_host_request_v1` transport carries complete v3 resource
descriptors in the optional `provider.resources_v3` array. The legacy
`provider.resources` array retains its v2 shape. Native hosts must reject a
request that mixes these arrays, and must not accept `resources_v3` for a v2
session. When `resources_v3` is absent, a v3 host can interpret legacy
resources as live; it must never discard explicitly supplied consistency.
Snapshot and generation-guard resources retain their exact generation value.
Transporting a descriptor does not itself verify or retain its resource: the
provider integration must retain its lease until the native reader is reaped.
When present, the optional host response `reader_lifecycle_v1` reports
`not_started`, `reaped`, or `unconfirmed` for the provider child. Only a
successful wait/reap permits `reaped`; a missing response, transport error,
or timeout does not imply it. This field is optional for older v2 hosts.
The development hosts support immutable resources through a trusted
provider registration hook. Lab uses the mixer response. Better Call Bliss
binds the optimizer's route or bridge result to the job ID, exact request
SHA-256 and unique provider ID. In that result, `guidance_reader_lifecycle`
uses the same three states. A verified `not_started` or `reaped` permits
release; missing, duplicate or unconfirmed proof does not. Restart alone is
not proof. Provider-owned durable storage must survive unresolved readers.

```mermaid
sequenceDiagram
    participant H as Host
    participant P as Guidance provider
    H->>P: describe(version, scopes, policies, preparation capabilities)
    P-->>H: manifest(identity, channels, requirements, groups)
    H->>H: Validate identity and negotiate enabled channels
    H->>P: prepare(job, selected channels, options, anchors, resources)
    P-->>H: prepared(snapshot and diagnostics)
    loop One or more bounded batches
        H->>P: score(context, candidates)
        P-->>H: scores(signals and diagnostics)
        H->>H: Validate batch and apply host policy
    end
    H->>P: close
    P-->>H: closed
```

Messages are UTF-8 JSON objects, one per line on stdin/stdout. The provider
reserves stdout for protocol messages and sends operational logs to stderr.
Only `spi_version: 3` and `bliss-guidance-jsonl-v3` negotiate this contract;
no v2 fallback is implied. A manifest is limited to 1 MiB encoded. The host
must enforce that limit **while reading**, before allocating an unbounded line.
Other message and batch limits and deadlines are owned and enforced by the
host; neither the schema nor deserialization alone imposes those limits.
Providers may additionally declare a positive `max_candidates_per_score` in
their manifest. This is a hard per-request limit, not a limit on the complete
candidate cohort. Every declared channel must require the host capability
`bounded_score_batches_v1`; a host advertises that capability only if it can
score the complete cohort in bounded requests within the same prepared session,
validate each response and enforce the limit. Hosts must apply any stricter
local bound too. A provider with this requirement must not be used by a host
that does not negotiate the capability. Omission of the limit makes no claim
about a provider's capacity and does not remove host-owned bounds. The schema
checks the numeric bound; manifest decoding enforces the capability requirement.
See the synthetic [complete JSONL session](fixtures/guidance-v3-session.jsonl)
for concrete messages, including a resource and a structured explanation.
The example path is illustrative and is not an executable configuration.
A deliberately neutral [`v3_mock_provider`](examples/v3_mock_provider.rs)
can be run with `cargo run --example v3_mock_provider`; it reads JSONL requests
from stdin and writes responses to stdout. It reads no database or network
data and is a protocol test fixture, not a production guidance provider.
The explicit `v3_process` test runs this example as a child process and checks
its JSONL response sequence against the v3 schema and negotiation helpers;
CI builds the example and runs that test separately.

## Negotiation and policy

`describe` declares host-supported scopes, policy identifiers and preparation
capabilities. `manifest` declares the provider identity, its opaque optional
capabilities and provider-local channels. Each channel declares its scopes,
supported host policies and optional required preparation capabilities. The
host validates the manifest against the identity of the executable it launched.
Unfamiliar optional capability and policy identifiers remain data; a host must
never guess their semantics or substitute a different policy. Unknown optional
message fields may be ignored; functionality that must not be ignored must be
expressed through required capabilities or a new protocol version.

An inseparable group identifies channels that must be activated together.
Channel identifiers must be unique, every group must be nonempty and reference
declared channels, and a channel may belong to at most one group. If a member
is disabled or unsupported, the group is unavailable; independent channels
remain eligible. The host-owned [negotiation report](schemas/guidance-negotiation-report-v3.schema.json)
identifies the provider, scope, selected policies, channel status and reason
without provider-specific wording. The host controls localization and logging.

A provider may explicitly declare `signal_families`, each with a `family_id`,
provider-local `channels`, a `scope` and a versioned `combination_rule`.
Members must exist and support that scope; one channel may not be assigned to
multiple families in the same scope. The host advertises supported rules in
`aggregation_capabilities` (omitting the array means none). A required rule
the host does not support makes only its affected channels, and any dependent
inseparable group, unavailable. Unrelated channels remain usable. Across
providers, families remain provider-local by default. Each provider must set
`shared: true` and use the same family ID and scope to opt into a shared
interpretation; hosts must reject conflicting rules and must not infer
overlap from a channel's name or label. The shared
`bounded_family_contribution` helper supplies one bounded signed calculation;
its use still requires an explicitly advertised, agreed rule identifier.

`prepare.selected_channels` lists explicit host selections as `{channel,
policy, weight, target_percent?}`. `weight` is finite and in `[-1, 1]`;
explicit zero is a value, not inheritance or a missing selection. A
`target_share` selection requires `target_percent` from 0 to 100; a
`bounded_influence` selection has no non-null target. Unknown policies are
preserved but must not be activated. Before sending `prepare`, the host
removes channels that are inactive in every scope it will use. A channel
active in any requested scope is retained; each subsequent score batch still
uses the corresponding scope-specific negotiation result. Explicit zero is
retained for an active channel. Negotiation reports retain the exact selected
policy parameters; a changed selection requires renegotiation. The host applies policy; a provider must
not use the host's weight to perform a second adjustment. A host permitting
target-share policies must enforce its own cross-provider conflict rule before
using them. The agreed first-iteration host rule allows at most one active
target-share policy across the host's enabled providers.

Provider integrations may declare a generic
[`guidance-control-binding-v3`](schemas/guidance-control-binding-v3.schema.json)
to map resolved controls to a selection. `weight_control` names a numeric
effective setting and `weight_divisor` converts it to the signed `[-1, 1]`
weight; a fixed policy or an explicit mapping from a mode control chooses the
policy. A target-share selection also names a numeric `target_control` in
`[0, 100]`. The host resolves defaults and overrides first, preserving explicit
zero; an absent setting or unmapped mode is an error, never an implicit zero
or fallback policy. The native manifest independently declares which policies
the channel supports. The host checks both declarations before activation.
It also rejects duplicate channel bindings, references to missing controls or
channels, undeclared policy choices, and target-share mappings without a
declared target control. A declared policy unknown to the host is retained
for diagnostics but is not activated.
Control labels, translated text and presentation remain the responsibility of
the provider's integration descriptor, not this native binding.

## Identity, inputs and results

Artifacts are immutable inputs identified by a trusted path, kind and SHA-256;
the provider verifies their contents before use. Resources are trusted,
read-only inputs whose owner controls their identity and consistency. Paths,
executables and resource access must come from trusted integration
configuration, not arbitrary playlist or form input. A syntactically valid hash
or `read_only` declaration does not itself verify contents or enforce access.
Each v3 resource explicitly declares `consistency`: `snapshot` with a
nonempty generation token for an immutable session snapshot,
`generation_guard` with a token for a mutable source whose owner must verify
the generation remains unchanged, or `live` when the consumer explicitly
accepts changes during a session. A declaration does not implement a guard;
the integration must supply and verify the corresponding guarantee. A host
must not use `live` to satisfy a provider's snapshot requirement.

The host provides anchor tokens in `prepare`. A score context may reference
only tokens prepared in that session. Candidate IDs belong to the host and are
unique within each batch. Providers may translate these identities internally
but return the original candidate IDs; missing or ambiguous bindings must not
be invented. A missing signal is neutral and is distinct from a valid zero,
an unsupported channel or provider failure.

Candidates and anchors may additionally carry up to 64 namespaced identity
assertions as `{namespace, value}` pairs. Namespaces are opaque to the host
contract: a third party can introduce one without adding a field or a
provider-name branch. Duplicate pairs and blank identifiers are invalid;
namespace and value are bounded to 128 and 1024 UTF-8 bytes respectively.
An assertion does not prove that two records refer to the same entity: the
provider remains responsible for source-specific identity verification and
must treat missing or ambiguous bindings as absent evidence.

Each score response must match the provider and request ID and contain only
current-batch candidate IDs, active channels and the requested scope. The pair
`(candidate_id, channel)` must not repeat within that response. Signals have
finite scores in `[-1, 1]` and finite confidence in `[0, 1]`. An invalid batch
is rejected rather than silently clamped or assigned to another candidate.
Structured observations and diagnostic events are data for host-owned output;
they do not authorize a provider to choose tracks or render host log lines.
An optional per-signal `explanations` array supplies provider-owned
`message_key` identifiers and scalar `parameters` for a host to localize and
render using trusted provider metadata. Unknown keys require a safe generic
fallback; providers must not send secrets or rendered HTML. There may be at
most eight explanations per signal, each with at most 16 parameters and 4 KiB
of encoded JSON. Hosts must escape values for their output context. The
provider descriptor and host integration still need to agree on the actual
translation-key catalog; the native SPI does not load localization files.
Provider integrations may supply
[`guidance-presentation-v3`](schemas/guidance-presentation-v3.schema.json)
metadata mapping channel IDs and explanation keys to their own translation
tokens. A host checks channel mappings against the native manifest and looks
up tokens using the provider's integration; an unmapped key remains a safe
generic fallback, not an instruction to render provider-supplied markup.

A native host using `guidance_host_response_v1` can additionally return
`v3_signals`: the validated v3 signals corresponding to its ordinary
`signals`, retaining their structured explanations. A v2 session omits this
field. This carries data to the consuming host; it does not by itself provide
localized labels or render explanations.

For host-owned result diagnostics, the
[`guidance_selection_trace_v3`](schemas/guidance-selection-trace-v3.schema.json)
records each candidate's provider, channel, contextual anchors, signal,
confidence, effective policy and applied adjustment. A host may also include
its final score and the `family_id` and family adjustment when applicable.
Adjustment kinds distinguish an `additive_score` from a
`multiplicative_factor` or `target_share_multiplier`; unfamiliar kinds remain
opaque and must not be reinterpreted. The host generates the trace after
applying its own formula; the structure does not standardize the different
selection formulas of individual hosts. Its renderer remains host-owned.

## Failure, ownership and cleanup

Hosts must use finite deadlines, validate protocol and response identity, and
handle malformed messages, crashes and timeouts as failure of the affected
provider/session, without suppressing independent providers. Missing signals
alone are not failures. They must terminate and reap provider processes before
releasing the session's temporary files or resource leases. Owners retain
trusted artifacts until all readers stop; mutable resources need an explicit
snapshot or generation guard whenever a consistent view is required. Hosts
must isolate concurrent sessions and make cancellation and orphan cleanup
bounded and safe. A provider must never delete an input merely because it was
passed a path.

The Rust helpers validate selected pieces of the contract, including manifest
identity, group membership, policy negotiation, request identity, score
context and score-response membership. They do **not** launch processes,
enforce stream limits, hash files, bind external identities, manage SQLite
snapshots or clean up resources. Hosts and providers must implement and test
those responsibilities before an end-to-end v3 migration can be considered
complete.
