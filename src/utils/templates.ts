import type { Language, PublicQuestion } from "../types";

const norm = (dt: string) => dt.trim().replace(/\s+/g, "");

export function toJavaType(raw: string): string {
  switch (norm(raw)) {
    case "int":
    case "integer":
      return "int";
    case "Integer":
      return "Integer";
    case "long":
      return "long";
    case "Long":
      return "Long";
    case "float":
      return "float";
    case "Float":
      return "Float";
    case "double":
      return "double";
    case "Double":
      return "Double";
    case "boolean":
    case "bool":
      return "boolean";
    case "Boolean":
      return "Boolean";
    case "char":
      return "char";
    case "Character":
      return "Character";
    case "String":
    case "string":
    case "str":
      return "String";
    case "int[]":
      return "int[]";
    case "long[]":
      return "long[]";
    case "float[]":
      return "float[]";
    case "double[]":
      return "double[]";
    case "boolean[]":
    case "bool[]":
      return "boolean[]";
    case "char[]":
      return "char[]";
    case "String[]":
    case "string[]":
    case "str[]":
      return "String[]";
    case "int[][]":
      return "int[][]";
    case "long[][]":
      return "long[][]";
    case "double[][]":
      return "double[][]";
    case "boolean[][]":
      return "boolean[][]";
    case "char[][]":
      return "char[][]";
    case "String[][]":
    case "string[][]":
      return "String[][]";
    case "List<Integer>":
    case "list[int]":
      return "List<Integer>";
    case "List<Long>":
      return "List<Long>";
    case "List<Double>":
    case "list[float]":
      return "List<Double>";
    case "List<Float>":
      return "List<Float>";
    case "List<Boolean>":
    case "list[bool]":
      return "List<Boolean>";
    case "List<String>":
    case "list[str]":
      return "List<String>";
    case "List<Character>":
      return "List<Character>";
    case "List<List<Integer>>":
    case "list[list[int]]":
      return "List<List<Integer>>";
    case "List<List<String>>":
    case "list[list[str]]":
      return "List<List<String>>";
    case "List<List<Double>>":
      return "List<List<Double>>";
    case "Map<String,Integer>":
      return "Map<String, Integer>";
    case "Map<String,String>":
      return "Map<String, String>";
    case "Map<String,Double>":
      return "Map<String, Double>";
    case "Map<String,Boolean>":
      return "Map<String, Boolean>";
    case "Map<Integer,Integer>":
      return "Map<Integer, Integer>";
    case "Map<Integer,String>":
      return "Map<Integer, String>";
    default:
      return "Object";
  }
}

export function toPythonType(raw: string): string {
  switch (norm(raw)) {
    case "int":
    case "integer":
    case "Integer":
    case "long":
    case "Long":
      return "int";
    case "float":
    case "Float":
    case "double":
    case "Double":
      return "float";
    case "boolean":
    case "bool":
    case "Boolean":
      return "bool";
    case "char":
    case "Character":
    case "String":
    case "string":
    case "str":
      return "str";
    case "int[]":
    case "long[]":
    case "List<Integer>":
    case "List<Long>":
    case "list[int]":
      return "List[int]";
    case "float[]":
    case "double[]":
    case "List<Float>":
    case "List<Double>":
    case "list[float]":
      return "List[float]";
    case "boolean[]":
    case "bool[]":
    case "List<Boolean>":
    case "list[bool]":
      return "List[bool]";
    case "char[]":
    case "String[]":
    case "string[]":
    case "str[]":
    case "List<Character>":
    case "List<String>":
    case "list[str]":
      return "List[str]";
    case "int[][]":
    case "long[][]":
    case "List<List<Integer>>":
    case "list[list[int]]":
      return "List[List[int]]";
    case "double[][]":
    case "List<List<Double>>":
      return "List[List[float]]";
    case "boolean[][]":
      return "List[List[bool]]";
    case "char[][]":
    case "String[][]":
    case "string[][]":
    case "List<List<String>>":
    case "list[list[str]]":
      return "List[List[str]]";
    case "Map<String,Integer>":
      return "Dict[str, int]";
    case "Map<String,String>":
      return "Dict[str, str]";
    case "Map<String,Double>":
      return "Dict[str, float]";
    case "Map<String,Boolean>":
      return "Dict[str, bool]";
    case "Map<Integer,Integer>":
      return "Dict[int, int]";
    case "Map<Integer,String>":
      return "Dict[int, str]";
    default:
      return "Any";
  }
}

export function generateTemplate(
  question: PublicQuestion,
  language: Language,
  methodName = "solve"
): string {
  const safeMethod = methodName.trim() || "solve";

  if (language === "java") {
    const needsUtil =
      question.inputs.some(
        (i) => i.dataType.includes("List") || i.dataType.includes("Map") || i.dataType.includes("list")
      ) ||
      question.returnType.includes("List") ||
      question.returnType.includes("Map") ||
      question.returnType.includes("list");

    const params = question.inputs
      .map((i) => `${toJavaType(i.dataType)} ${i.name}`)
      .join(", ");
    const ret = toJavaType(question.returnType);
    const importLine = needsUtil ? "import java.util.*;\n\n" : "";

    return `${importLine}class ${question.className} {\n    public ${ret} ${safeMethod}(${params}) {\n        \n    }\n}\n`;
  }

  // Python
  const pyParams = question.inputs
    .map((i) => `${i.name}: ${toPythonType(i.dataType)}`)
    .join(", ");
  const pyRet = toPythonType(question.returnType);
  const allPyTypes = [pyRet, ...question.inputs.map((i) => toPythonType(i.dataType))];
  const imports: string[] = [];
  if (allPyTypes.some((t) => t.includes("List"))) imports.push("List");
  if (allPyTypes.some((t) => t.includes("Dict"))) imports.push("Dict");
  if (allPyTypes.some((t) => t.includes("Any"))) imports.push("Any");
  const importHeader =
    imports.length > 0 ? `from typing import ${imports.join(", ")}\n\n` : "";

  const selfParams = pyParams ? `self, ${pyParams}` : "self";
  return `${importHeader}class ${question.className}:\n    def ${safeMethod}(${selfParams}) -> ${pyRet}:\n        pass\n`;
}

export function formatSignature(
  question: PublicQuestion,
  language: Language,
  methodName = "solve"
): string {
  const safeMethod = methodName.trim() || "solve";
  if (language === "java") {
    const params = question.inputs
      .map((i) => `${toJavaType(i.dataType)} ${i.name}`)
      .join(", ");
    return `public ${toJavaType(question.returnType)} ${safeMethod}(${params})`;
  }
  const params = question.inputs
    .map((i) => `${i.name}: ${toPythonType(i.dataType)}`)
    .join(", ");
  return `def ${safeMethod}(self${params ? `, ${params}` : ""}) -> ${toPythonType(question.returnType)}`;
}
