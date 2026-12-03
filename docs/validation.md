# IDEF0 validation and ISO/IEC/IEEE 31320-1:2012

The semantic validator uses the international IDEF0 publication as its reference.
It does not use FIPS PUB 183 as the normative basis. National or company rules
must not silently replace the international rules.

## Evidence and limits

The [ISO catalogue](https://www.iso.org/standard/60615.html) identifies the current
publication. The [IEEE catalogue](https://standards.ieee.org/ieee/31320-1/5545/)
identifies it as an adoption of IEEE 1320.1-1998. The international foreword in the
[ANSI preview](https://webstore.ansi.org/preview-pages/ISO/preview_ISO%2BIEC%2BIEEE%2B31320-1-2012.pdf)
confirms that relationship.

The implementation was checked against these public excerpts of the primary text:

- [International preview, clause 2.1.1](https://cdn.standards.iteh.ai/samples/60615/1a1f86fa91544e25b8ae53954ba73688/ISO-IEC-IEEE-31320-1-2012.pdf):
  the required A-0 context and its model identification, purpose and viewpoint.
- [International preview, printed pages 48-58](https://www.normsplash.com/Samples/ISO/162743767/ISO-IEC-IEEE-31320-1-2012-en-2.pdf):
  Annex B definitions 12-22 and the explanatory material in Annex C.

**Coverage is partial.** The complete normative body was not available during
this change. Annex B is explicitly informative; its formalization is evidence of
the published model structure, not an independently binding set of requirements.
Diagnostics based on it explicitly say `informative formalization`. These checks
implement that structure, but must not be described as a complete audit of every
mandatory provision. The normative clauses and references must be audited against
a complete authorized copy before making a full conformance claim.

## Release 2 coverage matrix

The section numbers below follow the [published contents, pp. vii–viii](https://cdn.standards.iteh.ai/samples/60615/1a1f86fa91544e25b8ae53954ba73688/ISO-IEC-IEEE-31320-1-2012.pdf). Section headings identify audit scope. The evidence column identifies the text or implementation used for the current check.

| Standard area | Applies to | Evidence for this implementation | Method and remaining work |
| --- | --- | --- | --- |
| 1–3, scope, vocabulary and references | Interpretation of the document | Catalogue and published preview | Reference material. Section 2.1.1 also supplies context checks. |
| 4, 7.1–7.8, model and diagram organization | Context, decomposition and model identity | 2.1.1 and Annex B definitions 12–18 | Partial automation for metadata, box counts and numbering. Expert reviews purpose and viewpoint. Optional context diagrams remain open. |
| 5.1–5.4, 9.1–9.2, boxes and connections | Functions, names and arrows | Annex B definition 12 and editor structure checks | Partial automation for control, output and direction. Expert reviews naming and diagram readability. |
| 5.5, calls | Local call with a stored target | ErLu’s call creation command. Annex B.4 explicitly leaves calls outside its formalization. | Automatic check of the local encoding. Clause-level review of call notation and external calls remains open. |
| 6.1–6.8, semantics | Roles, branching, ambiguity and activity interpretation | Annex B definitions 12 and 20 for the implemented subset | Automatic role/direction checks. Expert reviews meaning, ambiguous branches and activation. |
| 7.8, 9.3, 11, boundary correspondence and ICOM | Non-context boundary arrows and the referenced parent attachment | Annex B definition 20 and the stored ErLu interface port | Automatic direction and parent-role checks. Spatial ordering and printed codes are exercised by a three-page PDF test. Coincident parent attachments produce a warning. |
| 9.4, tunnels | Endpoints on decomposed boxes and linked child boundaries | Annex B definition 21 and ErLu’s synchronized endpoint flags | Automatic check for an unrepresented untunneled parent attachment and inconsistent linked flags. An explicit distant endpoint is validated and traced through a skipped level. An expert identifies the endpoint of an unlinked tunnel. |
| 8.1–8.5, 9.5, presentation | Diagram, text, glossary and supplementary pages, model notes | Published contents and Annex C examples | Expert inspects the exported sheet. Clause-level layout and note checks remain open. |
| 10.1–10.7, 11, identifiers and references | Boxes, sheets, tree/index and feature references | Annex B definitions 12–14 for node numbering | Partial automation for node numbers. Audit of page and feature reference expressions remains open. |

In **Tools → Validation**, select a finding to open its sheet and select the indicated object. Sheet-wide findings open the sheet and clear the previous selection. For an arrow, use the path bar to inspect its connected sheets. Run validation again after editing. [End-to-end acceptance and exported sheets](acceptance.md)

### Reproducible rule examples

Open the [common valid model](../crates/erlu-core/tests/fixtures/validation/valid.idef0) and run validation. It has an unrepresented downward tunnel, a connected parent control used as a child mechanism, and a local call to a different block. Each file below changes one field and produces exactly one error. The tests open each file and invoke the same `validate` action as the editor.

| Diagnostic and source | Valid case | Error example and location |
| --- | --- | --- |
| `missing_child_interface`, Annex B definition 21 (informative) | Parent input is tunneled at the box and has no child boundary | [Tunnel flag cleared](../crates/erlu-core/tests/fixtures/validation/missing_child_interface.idef0), sheet 1, arrow 5 |
| `interface_tunnel_mismatch`, ErLu | Boundary and linked parent attachment have matching tunnel flags | [Only the child boundary is marked](../crates/erlu-core/tests/fixtures/validation/interface_tunnel_mismatch.idef0), sheet 6, arrow 7 |
| `icom_parent_role`, ErLu | The recorded parent role is control, and the receiving child block uses the arrow as a mechanism | [Recorded parent role changed to mechanism](../crates/erlu-core/tests/fixtures/validation/icom_parent_role.idef0), sheet 6, arrow 7 |
| `invalid_call_mechanism`, ErLu | A mechanism boundary connects to a calling block's mechanism port and refers to another callable block on that sheet | [Call refers to its own block](../crates/erlu-core/tests/fixtures/validation/invalid_call_mechanism.idef0), sheet 6, arrow 15 |

Run `cargo test --locked -p erlu-core --test validation` to reproduce the checks. The examples exercise validation of saved documents, including states the creation commands ordinarily prevent.

### Printed ICOM and arrow paths

On each child sheet ErLu numbers the attachments to its parent block separately for each role. Input/output attachments are ordered from top to bottom and control/mechanism attachments from left to right. A tunneled attachment still occupies its parent-side position. A connected, untunneled child boundary prints the letter and number of its parent attachment. Calls, placeholders and the A-0 context have no printed boundary code. The concrete print convention follows the published illustration in [FIPS 183 §3.3.2.8](https://nvlpubs.nist.gov/nistpubs/Legacy/FIPS/fipspub183.pdf#page=34). The ISO evidence for the underlying correspondence is Annex B definition 20.

| Diagnostic (ErLu) | Correct example | Incorrect example |
| --- | --- | --- |
| `icom_ambiguous_position` (warning) | [Two controls at distinct positions](../crates/erlu-core/tests/fixtures/validation/icom-trace-valid.idef0), arrow 16 prints C1, arrow 3 prints C2 | [Two controls at one position](../crates/erlu-core/tests/fixtures/validation/icom_ambiguous_position.idef0), sheet 1, arrow 16. Print order uses stable ID to break ties. |
| `invalid_tunnel_target` (error) | [Upward tunneled input 32 refers to ancestor input 5](../crates/erlu-core/tests/fixtures/validation/icom-trace-valid.idef0) | [Input 32 refers to an ordinary output](../crates/erlu-core/tests/fixtures/validation/invalid_tunnel_target.idef0), sheet 26, arrow 32. |

Selecting an arrow highlights all segments joined through junctions, parent interfaces and explicit tunnel references. Select a node in the path bar to follow the flow to that sheet. On a tunneled child boundary choose **Tunnel endpoint** to link a matching attachment above the immediate parent, or remove an existing link. An unlinked tunnel ends the trace. Reusing a label on another sheet does not establish a connection.

The [PDF regression](../crates/erlu-core/tests/icom.rs) exports sheets 1, 6 and 26 in that order. With Poppler on PATH run `cargo test -p erlu-core --test icom -- --include-ignored` to extract and compare the codes on each PDF page.

## Implemented checks

| Code | Check | Evidence |
| --- | --- | --- |
| `model_name` | Nonblank full model name | 2.1.1 |
| `model_abbreviation` | Nonblank model name abbreviation | 2.1.1 |
| `model_purpose` | Nonblank purpose statement | 2.1.1 |
| `model_viewpoint` | Nonblank viewpoint statement | 2.1.1 |
| `context_block_count` | Exactly one context box, including detection of an empty context | 2.1.1; B.2.2, definition 13 |
| `decomposition_block_count` | 2-9 boxes on decomposition diagrams | B.2.2, definition 14 |
| `node_numbering` | Context node A0; unique, contiguous child numbers obtained by appending one digit to the parent, with A1-A9 below A0 | B.2.1-2, definitions 12-14 |
| `missing_control` | Each function has a control; input alone is insufficient | B.2.1, definition 12 |
| `missing_output` | Each function has an output | B.2.1, definition 12 |
| `incomplete_interface` | Existing, untunneled interface placeholders must be connected | B.3, definition 20; partial interface check |
| `missing_boundary_interface` | Untunneled child boundaries reference a parent interface | B.3, definition 20 |
| `invalid_parent_interface` | The referenced arrow touches this diagram’s parent box in the corresponding incoming/outgoing direction | B.3, definition 20 |
| `boundary_direction` | Incoming boundaries use I/C/M; outgoing boundaries use O | Incoming/outgoing correspondence in B.3, definition 20 |

Inputs and non-call mechanisms are optional. A connected tunneled control still
counts as a control. Interface placeholders and call arrows do not satisfy the
control/output checks. The 2-9 range differs from the historical FIPS 3-6 rule and
from the former editor-specific 3-8 range.

`source` and `reference` accompany diagnostics in the API and GUI. References name
the excerpt actually inspected; they do not pretend that the inaccessible normative
clauses were reviewed. Stable code `missing_input_control` was replaced by
`missing_control` because its former meaning allowed input to substitute for control.

## Editor advisories

Matching input/output labels and repeated labels are warnings with `source: erlu`;
they do not prove that object meanings coincide. Cost aggregation, all-tunneled
connections and absence of a direct sibling connection remain editor warnings.
An empty block title is an editor error; an unchanged placeholder title is an editor warning. Grammatical correctness and whether a
name meaningfully describes a function require human review.

The former `interface_role_change` and `output_as_mechanism` warnings were removed:
role changes are permitted by Annex B definition 20 and an output can supply a
resource to another activity. Neither case is automatically an error.

## Representation and compatibility

`meta.title` is the full model name. `meta.model_abbreviation`, `meta.purpose` and
`meta.viewpoint` are descriptive strings editable in Properties and through
`document_metadata`. Missing fields in older v1 files default to empty strings;
those files remain editable and receive missing-statement diagnostics. No file
migration or automatic save is performed.

New node numbers concatenate digits (A11, A121), replacing the former dotted
presentation (A1.1). Existing dotted values are preserved on load and diagnosed;
renumbering a parent or its children generates canonical numbers. Deleting a child
box compacts the surviving sibling numbers while preserving their order and stable
IDs, and updates descendant numbers in the same undoable transaction. Deleting
an arrow does not renumber unrelated nodes. The root diagram reference is A-0;
this is distinct from its box node A0.

The validator does not prevent editing, loading, saving or exporting an unfinished
model; structural integrity remains a separate prerequisite for engine operations.
A clean report covers only the checks listed above. It does not certify page layout,
context-statement presentation in SVG/PDF, grammar, arrow-label meaning, all tunnel
relations, call semantics, optional context diagrams or all clauses
of the standard. Those areas need the complete normative text and, where necessary,
additional model or rendering support.
