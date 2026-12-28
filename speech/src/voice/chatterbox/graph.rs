//! The decoder model draws its own random numbers, so the same tokens sound different every time.
//! This rewrites the model as it is loaded so that it takes those numbers from us: every random
//! node becomes an input, cut to the size the node would have made. The file on disk stays as it
//! is.
//!
//! An ONNX model is a protocol buffer message. Only the few fields this needs are read or written.

/// The message fields used, by their numbers in `onnx.proto`.
const MODEL_GRAPH: u64 = 7;
const GRAPH_NODE: u64 = 1;
const GRAPH_INITIALIZER: u64 = 5;
const GRAPH_INPUT: u64 = 11;
const NODE_INPUT: u64 = 1;
const NODE_OUTPUT: u64 = 2;
const NODE_OP: u64 = 4;
/// Element types.
const FLOAT: u64 = 1;
const INT64: u64 = 7;
/// Every noise input has this many dimensions.
const RANK: usize = 3;

/// How the numbers a node asked for are spread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spread {
    /// Around nought, one wide.
    Normal,
    /// Between nought and one.
    Uniform,
}

/// The rewritten model, and what its new inputs are called and want, in the graph's order.
#[derive(Debug)]
pub(super) struct Rewritten {
    pub(super) model: Vec<u8>,
    pub(super) inputs: Vec<(String, Spread)>,
}

/// One field of a message.
struct Field<'a> {
    number: u64,
    /// The whole field as it was written, key and all.
    whole: &'a [u8],
    /// What a length delimited field holds.
    held: Option<&'a [u8]>,
}

fn number(from: &mut &[u8]) -> Option<u64> {
    let mut value = 0_u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = from.split_first()?;
        *from = rest;
        value |= u64::from(byte & 0x7f).checked_shl(shift)?;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn fields(mut message: &[u8]) -> Option<Vec<Field<'_>>> {
    let mut found = Vec::new();
    while !message.is_empty() {
        let start = message;
        let key = number(&mut message)?;
        let mut held = None;
        let skip = match key & 7 {
            0 => {
                number(&mut message)?;
                0
            }
            1 => 8,
            2 => usize::try_from(number(&mut message)?).ok()?,
            5 => 4,
            _ => return None,
        };
        let (value, rest) = message.split_at_checked(skip)?;
        if key & 7 == 2 {
            held = Some(value);
        }
        message = rest;
        found.push(Field {
            number: key >> 3,
            whole: start.get(..start.len().checked_sub(rest.len())?)?,
            held,
        });
    }
    Some(found)
}

fn put_number(into: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        into.push(value.to_le_bytes()[0] | 0x80);
        value >>= 7;
    }
    into.push(value.to_le_bytes()[0]);
}

fn put_varint(into: &mut Vec<u8>, field: u64, value: u64) {
    put_number(into, field << 3);
    put_number(into, value);
}

fn put(into: &mut Vec<u8>, field: u64, held: &[u8]) {
    put_number(into, field << 3 | 2);
    put_number(into, u64::try_from(held.len()).unwrap_or(u64::MAX));
    into.extend_from_slice(held);
}

/// A node with these inputs and one output.
fn node(op: &str, inputs: &[&str], output: &str) -> Vec<u8> {
    let mut made = Vec::new();
    for input in inputs {
        put(&mut made, NODE_INPUT, input.as_bytes());
    }
    put(&mut made, NODE_OUTPUT, output.as_bytes());
    put(&mut made, NODE_OP, op.as_bytes());
    made
}

/// A constant list of whole numbers.
fn constant(name: &str, values: [i64; RANK]) -> Vec<u8> {
    let mut made = Vec::new();
    // TensorProto: dims 1, data_type 2, name 8, raw_data 9.
    put_varint(&mut made, 1, u64::try_from(RANK).unwrap_or(0));
    put_varint(&mut made, 2, INT64);
    put(&mut made, 8, name.as_bytes());
    let raw: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    put(&mut made, 9, &raw);
    made
}

/// A graph input of floats whose dimensions are only known when it is run.
fn float_input(name: &str) -> Vec<u8> {
    let mut shape = Vec::new();
    for axis in 0..RANK {
        // TensorShapeProto.Dimension: dim_param 2.
        let mut dimension = Vec::new();
        put(&mut dimension, 2, format!("{name}_{axis}").as_bytes());
        put(&mut shape, 1, &dimension);
    }
    // TypeProto.Tensor: elem_type 1, shape 2. TypeProto: tensor_type 1.
    let mut tensor = Vec::new();
    put_varint(&mut tensor, 1, FLOAT);
    put(&mut tensor, 2, &shape);
    let mut kind = Vec::new();
    put(&mut kind, 1, &tensor);
    // ValueInfoProto: name 1, type 2.
    let mut made = Vec::new();
    put(&mut made, 1, name.as_bytes());
    put(&mut made, 2, &kind);
    made
}

/// What a random node draws from, what it reads and what it writes.
fn random<'a>(parts: &[Field<'a>]) -> Option<(Spread, &'a str, &'a str)> {
    let text = |number| {
        parts
            .iter()
            .find(|part| part.number == number)
            .and_then(|part| std::str::from_utf8(part.held?).ok())
    };
    let spread = match text(NODE_OP) {
        Some("RandomNormalLike") => Spread::Normal,
        Some("RandomUniformLike") => Spread::Uniform,
        _ => return None,
    };
    Some((spread, text(NODE_INPUT)?, text(NODE_OUTPUT)?))
}

fn graph(old: &[u8], inputs: &mut Vec<(String, Spread)>) -> Option<Vec<u8>> {
    let mut made = Vec::new();
    let mut added = Vec::new();
    for field in fields(old)? {
        let drawn = match (field.number, field.held) {
            (GRAPH_NODE, Some(held)) => random(&fields(held)?),
            _ => None,
        };
        let Some((spread, like, output)) = drawn else {
            made.extend_from_slice(field.whole);
            continue;
        };
        // In the node's place, so the nodes stay in an order that can be run: the shape it would
        // have made, and that much of our input.
        let name = format!("noise_{}", inputs.len());
        let shape = format!("{name}_shape");
        let (starts, axes) = (format!("{name}_starts"), format!("{name}_axes"));
        put(&mut made, GRAPH_NODE, &node("Shape", &[like], &shape));
        let slice = node("Slice", &[&name, &starts, &shape, &axes], output);
        put(&mut made, GRAPH_NODE, &slice);
        put(&mut added, GRAPH_INITIALIZER, &constant(&starts, [0, 0, 0]));
        put(&mut added, GRAPH_INITIALIZER, &constant(&axes, [0, 1, 2]));
        put(&mut added, GRAPH_INPUT, &float_input(&name));
        inputs.push((name, spread));
    }
    made.extend(added);
    Some(made)
}

/// The model with its random nodes turned into inputs, or nothing if it cannot be read.
pub(super) fn rewrite(model: &[u8]) -> Option<Rewritten> {
    let mut made = Vec::new();
    let mut inputs = Vec::new();
    for field in fields(model)? {
        match (field.number, field.held) {
            (MODEL_GRAPH, Some(held)) => put(&mut made, MODEL_GRAPH, &graph(held, &mut inputs)?),
            _ => made.extend_from_slice(field.whole),
        }
    }
    Some(Rewritten {
        model: made,
        inputs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(op: &str) -> Vec<u8> {
        let mut graph = Vec::new();
        put(&mut graph, GRAPH_NODE, &node(op, &["like"], "noise"));
        let mut made = Vec::new();
        put_varint(&mut made, 1, 8);
        put(&mut made, MODEL_GRAPH, &graph);
        made
    }

    #[test]
    fn a_random_node_becomes_an_input() {
        let rewritten = rewrite(&model("RandomUniformLike"));
        assert!(rewritten.is_some());
        let Some(rewritten) = rewritten else { return };
        assert_eq!(rewritten.inputs, [("noise_0".to_owned(), Spread::Uniform)]);
        let ops = |text: &str| {
            rewritten
                .model
                .windows(text.len())
                .any(|part| part == text.as_bytes())
        };
        assert!(ops("Slice") && ops("noise_0") && !ops("Random"));
    }

    #[test]
    fn other_models_are_left_alone_and_rubbish_is_refused() {
        let other = model("Add");
        assert_eq!(rewrite(&other).map(|r| r.model), Some(other));
        assert!(rewrite(&[0x3a, 0x80]).is_none());
    }
}
