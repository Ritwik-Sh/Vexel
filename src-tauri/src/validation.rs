use serde_json::Value;

use crate::models::{RawQuestionPack, ValidationErrorItem};

/// Validates an imported JSON string strictly against the VEXEL question pack schema.
/// Returns either the parsed RawQuestionPack or a list of detailed path-annotated errors.
pub fn validate_pack_json(raw_json: &str) -> Result<RawQuestionPack, Vec<ValidationErrorItem>> {
    let mut errors: Vec<ValidationErrorItem> = Vec::new();

    let value: Value = match serde_json::from_str(raw_json) {
        Ok(v) => v,
        Err(err) => {
            return Err(vec![ValidationErrorItem {
                path: format!("line {}, column {}", err.line(), err.column()),
                message: format!("Invalid JSON syntax: {err}"),
            }]);
        }
    };

    let Some(root) = value.as_object() else {
        return Err(vec![ValidationErrorItem {
            path: "$".to_string(),
            message: "Root value must be a JSON object.".to_string(),
        }]);
    };

    // Root: name
    match root.get("name") {
        Some(Value::String(s)) if !s.trim().is_empty() => {}
        Some(Value::String(_)) => errors.push(err("name", "Quiz name must not be empty.")),
        Some(_) => errors.push(err("name", "Quiz name must be a string.")),
        None => errors.push(err("name", "Missing required property 'name'.")),
    }

    // Root: bonusTime
    validate_non_negative_number(root.get("bonusTime"), "bonusTime", &mut errors);

    // Root: bonusPoints
    validate_non_negative_number(root.get("bonusPoints"), "bonusPoints", &mut errors);

    // Root: questions
    match root.get("questions") {
        Some(Value::Array(questions)) => {
            if questions.is_empty() {
                errors.push(err("questions", "At least one question is required."));
            }
            for (q_idx, q_val) in questions.iter().enumerate() {
                validate_question(q_idx, q_val, &mut errors);
            }
        }
        Some(_) => errors.push(err("questions", "'questions' must be an array.")),
        None => errors.push(err("questions", "Missing required property 'questions'.")),
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    match serde_json::from_value::<RawQuestionPack>(value) {
        Ok(pack) => Ok(pack),
        Err(e) => Err(vec![ValidationErrorItem {
            path: "$".to_string(),
            message: format!("Schema deserialization failed: {e}"),
        }]),
    }
}

fn validate_question(q_idx: usize, val: &Value, errors: &mut Vec<ValidationErrorItem>) {
    let base = format!("questions[{q_idx}]");
    let Some(obj) = val.as_object() else {
        errors.push(err(&base, "Each question must be an object."));
        return;
    };

    // question title
    validate_non_empty_string(obj.get("question"), &format!("{base}.question"), errors);

    // difficulty (optional for backward compatibility; defaults to Medium when omitted)
    if let Some(diff_val) = obj.get("difficulty") {
        match diff_val {
            Value::String(s) if matches!(s.as_str(), "Easy" | "Medium" | "Hard") => {}
            Value::String(s) => errors.push(err(
                &format!("{base}.difficulty"),
                &format!("Invalid difficulty '{s}'. Expected 'Easy', 'Medium', or 'Hard'."),
            )),
            _ => errors.push(err(
                &format!("{base}.difficulty"),
                "Difficulty must be a string ('Easy', 'Medium', or 'Hard').",
            )),
        }
    }

    // description
    match obj.get("description") {
        Some(Value::String(_)) => {}
        Some(_) => errors.push(err(&format!("{base}.description"), "Must be a string.")),
        None => errors.push(err(&format!("{base}.description"), "Missing required property.")),
    }

    // className
    match obj.get("className") {
        Some(Value::String(s)) => {
            if !is_valid_identifier(s) {
                errors.push(err(
                    &format!("{base}.className"),
                    &format!("'{s}' is not a valid class identifier."),
                ));
            }
        }
        Some(_) => errors.push(err(&format!("{base}.className"), "Must be a string.")),
        None => errors.push(err(&format!("{base}.className"), "Missing required property.")),
    }

    // returnType
    match obj.get("returnType") {
        Some(Value::String(s)) if !s.trim().is_empty() => {
            if !is_supported_type(s) {
                errors.push(err(
                    &format!("{base}.returnType"),
                    &format!("Unsupported returnType '{s}'."),
                ));
            }
        }
        Some(_) => errors.push(err(&format!("{base}.returnType"), "Must be a non-empty string.")),
        None => errors.push(err(&format!("{base}.returnType"), "Missing required property.")),
    }

    // inputs
    let mut expected_arity: Option<usize> = None;
    match obj.get("inputs") {
        Some(Value::Array(inputs)) => {
            expected_arity = Some(inputs.len());
            let mut seen_names = std::collections::HashSet::new();
            for (i_idx, inp) in inputs.iter().enumerate() {
                let ip = format!("{base}.inputs[{i_idx}]");
                let Some(iobj) = inp.as_object() else {
                    errors.push(err(&ip, "Input parameter must be an object."));
                    continue;
                };
                match iobj.get("dataType") {
                    Some(Value::String(dt)) if !dt.trim().is_empty() => {
                        if !is_supported_type(dt) {
                            errors.push(err(
                                &format!("{ip}.dataType"),
                                &format!("Unsupported dataType '{dt}'."),
                            ));
                        }
                    }
                    _ => errors.push(err(&format!("{ip}.dataType"), "Must be a non-empty string.")),
                }
                match iobj.get("name") {
                    Some(Value::String(name)) if is_valid_identifier(name) => {
                        if !seen_names.insert(name.clone()) {
                            errors.push(err(
                                &format!("{ip}.name"),
                                &format!("Duplicate parameter name '{name}'."),
                            ));
                        }
                    }
                    Some(Value::String(name)) => errors.push(err(
                        &format!("{ip}.name"),
                        &format!("'{name}' is not a valid parameter identifier."),
                    )),
                    _ => errors.push(err(&format!("{ip}.name"), "Must be a valid identifier string.")),
                }
            }
        }
        Some(_) => errors.push(err(&format!("{base}.inputs"), "Must be an array.")),
        None => errors.push(err(&format!("{base}.inputs"), "Missing required property.")),
    }

    // examples
    match obj.get("examples") {
        Some(Value::Array(examples)) => {
            for (e_idx, ex) in examples.iter().enumerate() {
                let ep = format!("{base}.examples[{e_idx}]");
                let Some(eobj) = ex.as_object() else {
                    errors.push(err(&ep, "Example must be an object."));
                    continue;
                };
                validate_case_io(eobj, &ep, expected_arity, errors);
                if let Some(expl) = eobj.get("explanation") {
                    if !expl.is_string() && !expl.is_null() {
                        errors.push(err(&format!("{ep}.explanation"), "Explanation must be a string."));
                    }
                }
            }
        }
        Some(_) => errors.push(err(&format!("{base}.examples"), "Must be an array.")),
        None => errors.push(err(&format!("{base}.examples"), "Missing required property.")),
    }

    // testcases
    match obj.get("testcases") {
        Some(Value::Array(testcases)) => {
            if testcases.is_empty() {
                errors.push(err(
                    &format!("{base}.testcases"),
                    "At least one hidden testcase is required.",
                ));
            }
            for (t_idx, tc) in testcases.iter().enumerate() {
                let tp = format!("{base}.testcases[{t_idx}]");
                let Some(tobj) = tc.as_object() else {
                    errors.push(err(&tp, "Testcase must be an object."));
                    continue;
                };
                validate_case_io(tobj, &tp, expected_arity, errors);
                validate_non_negative_number(tobj.get("points"), &format!("{tp}.points"), errors);
            }
        }
        Some(_) => errors.push(err(&format!("{base}.testcases"), "Must be an array.")),
        None => errors.push(err(&format!("{base}.testcases"), "Missing required property.")),
    }

    // bonusPoints & negatives
    validate_non_negative_number(obj.get("bonusPoints"), &format!("{base}.bonusPoints"), errors);
    validate_non_negative_number(obj.get("negatives"), &format!("{base}.negatives"), errors);
}

fn validate_case_io(
    obj: &serde_json::Map<String, Value>,
    path: &str,
    expected_arity: Option<usize>,
    errors: &mut Vec<ValidationErrorItem>,
) {
    match obj.get("input") {
        Some(Value::Array(arr)) => {
            if let Some(arity) = expected_arity {
                if arr.len() != arity {
                    errors.push(err(
                        &format!("{path}.input"),
                        &format!("Expected {arity} argument(s) to match 'inputs', found {}.", arr.len()),
                    ));
                }
            }
        }
        Some(_) => errors.push(err(&format!("{path}.input"), "Must be an array of argument values.")),
        None => errors.push(err(&format!("{path}.input"), "Missing required property 'input'.")),
    }

    if !obj.contains_key("output") {
        errors.push(err(&format!("{path}.output"), "Missing required property 'output'."));
    }
}

fn validate_non_empty_string(val: Option<&Value>, path: &str, errors: &mut Vec<ValidationErrorItem>) {
    match val {
        Some(Value::String(s)) if !s.trim().is_empty() => {}
        Some(Value::String(_)) => errors.push(err(path, "Must not be empty.")),
        Some(_) => errors.push(err(path, "Must be a string.")),
        None => errors.push(err(path, "Missing required property.")),
    }
}

fn validate_non_negative_number(
    val: Option<&Value>,
    path: &str,
    errors: &mut Vec<ValidationErrorItem>,
) {
    match val {
        Some(Value::Number(n)) => match n.as_f64() {
            Some(f) if f.is_finite() && f >= 0.0 => {}
            _ => errors.push(err(path, "Must be a finite non-negative number.")),
        },
        Some(_) => errors.push(err(path, "Must be a number.")),
        None => errors.push(err(path, "Missing required property.")),
    }
}

fn is_valid_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn normalize_type(dt: &str) -> String {
    dt.trim().replace(" ", "")
}

pub fn is_supported_type(dt: &str) -> bool {
    let norm = normalize_type(dt);
    matches!(
        norm.as_str(),
        "int"
            | "integer"
            | "Integer"
            | "long"
            | "Long"
            | "float"
            | "Float"
            | "double"
            | "Double"
            | "boolean"
            | "bool"
            | "Boolean"
            | "char"
            | "Character"
            | "String"
            | "string"
            | "str"
            | "int[]"
            | "long[]"
            | "float[]"
            | "double[]"
            | "boolean[]"
            | "bool[]"
            | "char[]"
            | "String[]"
            | "string[]"
            | "str[]"
            | "int[][]"
            | "long[][]"
            | "double[][]"
            | "boolean[][]"
            | "String[][]"
            | "string[][]"
            | "char[][]"
            | "List<Integer>"
            | "List<Long>"
            | "List<Double>"
            | "List<Float>"
            | "List<Boolean>"
            | "List<String>"
            | "List<Character>"
            | "List<List<Integer>>"
            | "List<List<String>>"
            | "List<List<Double>>"
            | "list[int]"
            | "list[str]"
            | "list[float]"
            | "list[bool]"
            | "list[list[int]]"
            | "list[list[str]]"
            | "Map<String,Integer>"
            | "Map<String,String>"
            | "Map<String,Double>"
            | "Map<String,Boolean>"
            | "Map<Integer,Integer>"
            | "Map<Integer,String>"
            | "Object"
            | "any"
    )
}

fn err(path: &str, message: &str) -> ValidationErrorItem {
    ValidationErrorItem {
        path: path.to_string(),
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_good_pack() {
        let json = r#"{
            "name": "Sample Quiz",
            "bonusTime": 30,
            "bonusPoints": 5,
            "questions": [
                {
                    "question": "Add Two",
                    "description": "Return a + b",
                    "className": "Solution",
                    "returnType": "int",
                    "inputs": [
                        { "dataType": "int", "name": "a" },
                        { "dataType": "int", "name": "b" }
                    ],
                    "examples": [
                        { "input": [1, 2], "output": 3, "explanation": "1+2=3" }
                    ],
                    "testcases": [
                        { "input": [5, 7], "output": 12, "points": 10 }
                    ],
                    "bonusPoints": 5,
                    "negatives": 2
                }
            ]
        }"#;
        assert!(validate_pack_json(json).is_ok());
    }

    #[test]
    fn rejects_mismatched_arity_and_negative_points() {
        let json = r#"{
            "name": "Bad Quiz",
            "bonusTime": 30,
            "bonusPoints": 5,
            "questions": [
                {
                    "question": "Add",
                    "description": "desc",
                    "className": "123Invalid",
                    "returnType": "int",
                    "inputs": [{ "dataType": "int", "name": "a" }],
                    "examples": [{ "input": [1, 2], "output": 3 }],
                    "testcases": [{ "input": [1], "output": 1, "points": -5 }],
                    "bonusPoints": 0,
                    "negatives": 0
                }
            ]
        }"#;
        let errs = validate_pack_json(json).unwrap_err();
        assert!(errs.iter().any(|e| e.path.contains("className")));
        assert!(errs.iter().any(|e| e.path.contains("examples[0].input")));
        assert!(errs.iter().any(|e| e.path.contains("testcases[0].points")));
    }

    #[test]
    fn accepts_valid_difficulties_and_defaults_missing_to_medium() {
        use crate::models::Difficulty;

        let make_pack = |difficulty_field: &str| {
            format!(
                r#"{{
                    "name": "Diff Quiz",
                    "bonusTime": 15,
                    "bonusPoints": 2,
                    "questions": [
                        {{
                            "question": "Sample",
                            {difficulty_field}
                            "description": "desc",
                            "className": "Solution",
                            "returnType": "int",
                            "inputs": [{{ "dataType": "int", "name": "x" }}],
                            "examples": [{{ "input": [1], "output": 1 }}],
                            "testcases": [{{ "input": [2], "output": 2, "points": 5 }}],
                            "bonusPoints": 0,
                            "negatives": 0
                        }}
                    ]
                }}"#
            )
        };

        let easy = validate_pack_json(&make_pack(r#""difficulty": "Easy","#)).unwrap();
        assert_eq!(easy.questions[0].difficulty, Difficulty::Easy);

        let med = validate_pack_json(&make_pack(r#""difficulty": "Medium","#)).unwrap();
        assert_eq!(med.questions[0].difficulty, Difficulty::Medium);

        let hard = validate_pack_json(&make_pack(r#""difficulty": "Hard","#)).unwrap();
        assert_eq!(hard.questions[0].difficulty, Difficulty::Hard);

        let legacy = validate_pack_json(&make_pack("")).unwrap();
        assert_eq!(legacy.questions[0].difficulty, Difficulty::Medium);
    }

    #[test]
    fn rejects_invalid_difficulty_values() {
        let make_pack = |difficulty_json: &str| {
            format!(
                r#"{{
                    "name": "Bad Diff Quiz",
                    "bonusTime": 15,
                    "bonusPoints": 2,
                    "questions": [
                        {{
                            "question": "Sample",
                            "difficulty": {difficulty_json},
                            "description": "desc",
                            "className": "Solution",
                            "returnType": "int",
                            "inputs": [{{ "dataType": "int", "name": "x" }}],
                            "examples": [{{ "input": [1], "output": 1 }}],
                            "testcases": [{{ "input": [2], "output": 2, "points": 5 }}],
                            "bonusPoints": 0,
                            "negatives": 0
                        }}
                    ]
                }}"#
            )
        };

        for bad in [r#""easy""#, r#""Extreme""#, r#""""#, "123", "null", "true"] {
            let errs = validate_pack_json(&make_pack(bad)).unwrap_err();
            assert!(
                errs.iter().any(|e| e.path == "questions[0].difficulty"),
                "Expected difficulty error for {bad}, got {errs:?}"
            );
        }
    }
}
