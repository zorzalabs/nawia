//! The WebAssembly types of the values of a program.
//!
//! Strings, arrays, structs, enums and functions are objects that the engine
//! looks after (WasmGC). Each type of the program that is really used gets its
//! own WebAssembly type, so an `Array<Int>` holds plain numbers. The table is in
//! `docs/DESIGN.md` §6.
//!
//! Types can contain themselves, as in `enum Json { List(Array<Json>) }`. So a
//! type gets its number first and its contents later, and all of them go into
//! one group, inside of which they may name each other in any order.

use std::collections::HashMap;
use std::rc::Rc;

use nawia_types::tree::Program;
use nawia_types::{StructId, Type};
use wasm_encoder::{
    ArrayType, CompositeInnerType, CompositeType, FieldType, FuncType, HeapType, RefType,
    StorageType, StructType, SubType, TypeSection, ValType,
};

/// Parameters and result of a function.
pub(crate) type Signature = (Vec<ValType>, Option<ValType>);

/// The field of arrays and structs that says whether somebody else may hold
/// the same object. See "Values with copy on write" in the design.
pub(crate) const SHARED: u32 = 0;
/// The field of an array with the number of its items.
pub(crate) const LENGTH: u32 = 1;
/// The field of an array with the object that holds its items. It can have
/// room for more of them.
pub(crate) const ITEMS: u32 = 2;
/// The field of an enum value that says which variant it is.
pub(crate) const TAG: u32 = 0;
/// The field of a function value with its code.
pub(crate) const CODE: u32 = 0;

/// A reference to an object of the type with this number. All references may
/// be null: a variable has to start with something, and no program can see it
/// before its first value arrives.
pub(crate) fn reference(ty: u32) -> ValType {
    ValType::Ref(RefType {
        nullable: true,
        heap_type: HeapType::Concrete(ty),
    })
}

/// An `Array<T>`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ArrayInfo {
    /// The struct with the flag, the length and the items.
    pub ty: u32,
    /// The object with the items.
    pub backing: u32,
    /// How an item is stored. `()` needs no place.
    pub item: Option<ValType>,
}

/// A `Map<K, V>`: the flag and the length like an array, then the keys, the
/// values, the slots, the marks of the keys that are gone, and the end of
/// the rows. See `maps.rs`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MapInfo {
    pub ty: u32,
    /// The type `Array<K>`. The map holds the object with its items.
    pub keys: ArrayInfo,
    /// The type `Array<V>`, the same way.
    pub values: ArrayInfo,
    /// The object with the slots: numbers.
    pub slots: u32,
}

/// A `MapEntry<K, V>`. It never changes, so it has no flag.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EntryInfo {
    pub ty: u32,
    /// The field and the type of the key and of the value. A value of the
    /// type `()` has no field.
    pub fields: [Option<(u32, ValType)>; 2],
}

/// A struct of the program.
#[derive(Debug)]
pub(crate) struct StructInfo {
    pub ty: u32,
    /// For each field of the declaration, its number and type in WebAssembly.
    pub fields: Vec<Option<(u32, ValType)>>,
}

/// An enum of the program, an `Option` or a `Result`.
#[derive(Debug)]
pub(crate) struct EnumInfo {
    /// What all variants have in common: the tag.
    pub base: u32,
    pub variants: Vec<VariantInfo>,
}

#[derive(Debug)]
pub(crate) struct VariantInfo {
    pub ty: u32,
    /// The types of its values in Nawia.
    pub types: Vec<Type>,
    /// For each value, its field and type in WebAssembly.
    pub fields: Vec<Option<(u32, ValType)>>,
}

/// A type such as `fn(Int) -> Int`.
#[derive(Debug)]
pub(crate) struct FunctionInfo {
    /// The object: a reference to the code, and in subtypes of it also the
    /// variables that a closure took along.
    pub ty: u32,
    /// The type of the code. Its first parameter is the object itself.
    pub code: u32,
    pub params: Vec<Type>,
    pub result: Type,
}

pub(crate) struct Layout<'p> {
    program: &'p Program,
    /// The number of the first type here. Those of the runtime come before.
    first: u32,
    types: Vec<Option<SubType>>,
    /// The number of the type behind a reference to a value.
    known: HashMap<Type, u32>,
    arrays: HashMap<Type, ArrayInfo>,
    maps: HashMap<Type, MapInfo>,
    entries: HashMap<Type, EntryInfo>,
    /// The object with the slots of all maps, once one is needed.
    slots: Option<u32>,
    structs: HashMap<StructId, Rc<StructInfo>>,
    enums: HashMap<Type, Rc<EnumInfo>>,
    functions: HashMap<Type, Rc<FunctionInfo>>,
    signatures: HashMap<Signature, u32>,
    boxes: HashMap<ValType, u32>,
    /// Text: its bytes in UTF-8.
    pub string: u32,
    /// Text that is still growing: bytes with room at the end, and how many of
    /// them are used. The third field is for the time between two uses, when
    /// such objects wait in a list: it holds the next one.
    pub text: u32,
    /// What all arrays have in common: the flag and the length.
    pub any_array: u32,
}

impl<'p> Layout<'p> {
    pub fn new(program: &'p Program, first: u32) -> Self {
        let mut layout = Layout {
            program,
            first,
            types: Vec::new(),
            known: HashMap::new(),
            arrays: HashMap::new(),
            maps: HashMap::new(),
            entries: HashMap::new(),
            slots: None,
            structs: HashMap::new(),
            enums: HashMap::new(),
            functions: HashMap::new(),
            signatures: HashMap::new(),
            boxes: HashMap::new(),
            string: 0,
            text: 0,
            any_array: 0,
        };
        layout.string = layout.reserve(1);
        layout.fill(layout.string, array(StorageType::I8));
        layout.text = layout.reserve(1);
        let bytes = field(reference(layout.string), true);
        let next = field(reference(layout.text), true);
        let fields = vec![bytes, field(ValType::I32, true), next];
        layout.fill(layout.text, structure(fields, true, None));
        layout.any_array = layout.reserve(1);
        let fields = vec![field(ValType::I32, true), field(ValType::I32, true)];
        layout.fill(layout.any_array, structure(fields, false, None));
        layout
    }

    /// How WebAssembly stores a value of this type. `()` needs no place at all,
    /// and code of the type `Never` has no value.
    pub fn value(&mut self, ty: &Type) -> Option<ValType> {
        match ty {
            Type::Int => Some(ValType::I64),
            Type::Float => Some(ValType::F64),
            Type::Bool => Some(ValType::I32),
            Type::Unit | Type::Never | Type::Unknown(_) | Type::Error => None,
            Type::String => Some(reference(self.string)),
            _ => Some(reference(self.index(ty))),
        }
    }

    /// Whether values of this type have the flag for copy on write.
    pub fn is_flagged(ty: &Type) -> bool {
        matches!(ty, Type::Array(_) | Type::Struct(_) | Type::Map(..))
    }

    pub fn map(&mut self, ty: &Type) -> MapInfo {
        self.index(ty);
        self.maps[ty]
    }

    pub fn entry(&mut self, ty: &Type) -> EntryInfo {
        self.index(ty);
        self.entries[ty]
    }

    pub fn array(&mut self, ty: &Type) -> ArrayInfo {
        self.index(ty);
        self.arrays[ty]
    }

    pub fn structure(&mut self, id: StructId) -> Rc<StructInfo> {
        self.index(&Type::Struct(id));
        Rc::clone(&self.structs[&id])
    }

    /// For enums, `Option` and `Result`.
    pub fn variants(&mut self, ty: &Type) -> Rc<EnumInfo> {
        self.index(ty);
        Rc::clone(&self.enums[ty])
    }

    pub fn function(&mut self, ty: &Type) -> Rc<FunctionInfo> {
        self.index(ty);
        Rc::clone(&self.functions[ty])
    }

    /// A closure of the type `function` that took these values along.
    pub fn closure(&mut self, function: &FunctionInfo, captures: &[ValType]) -> u32 {
        let mut fields = vec![field(reference(function.code), false)];
        fields.extend(captures.iter().map(|&ty| field(ty, false)));
        let ty = self.reserve(1);
        self.fill(ty, structure(fields, true, Some(function.ty)));
        ty
    }

    /// The place of a `var` that a closure shares with the code around it.
    pub fn boxed(&mut self, value: ValType) -> u32 {
        if let Some(&ty) = self.boxes.get(&value) {
            return ty;
        }
        let ty = self.reserve(1);
        self.fill(ty, structure(vec![field(value, true)], true, None));
        self.boxes.insert(value, ty);
        ty
    }

    /// The type of a function with these parameters and this result.
    pub fn signature(&mut self, signature: Signature) -> u32 {
        if let Some(&ty) = self.signatures.get(&signature) {
            return ty;
        }
        let ty = self.reserve(1);
        self.fill(ty, function(&signature));
        self.signatures.insert(signature, ty);
        ty
    }

    /// The types of the values in each variant.
    fn variant_types(&self, ty: &Type) -> Vec<Vec<Type>> {
        match ty {
            Type::Option(value) => vec![vec![(**value).clone()], Vec::new()],
            Type::Result(value, error) => vec![vec![(**value).clone()], vec![(**error).clone()]],
            Type::Enum(id) => {
                let variants = self.program.enums[id.0].variants.iter();
                variants.map(|variant| variant.types.clone()).collect()
            }
            _ => unreachable!("only these types have variants"),
        }
    }

    /// The number of the type behind a reference to a value of type `ty`.
    fn index(&mut self, ty: &Type) -> u32 {
        if let Some(&index) = self.known.get(ty) {
            return index;
        }
        match ty {
            Type::Array(item) => {
                let backing = self.reserve(2);
                self.known.insert(ty.clone(), backing + 1);
                let item = self.value(item);
                // Something has to be there even for `()`, so that the object
                // knows how many items it has room for.
                let storage = item.map_or(StorageType::I8, StorageType::Val);
                self.fill(backing, array(storage));
                let flag = field(ValType::I32, true);
                let fields = vec![flag, flag, field(reference(backing), true)];
                self.fill(backing + 1, structure(fields, true, Some(self.any_array)));
                let info = ArrayInfo {
                    ty: backing + 1,
                    backing,
                    item,
                };
                self.arrays.insert(ty.clone(), info);
            }
            Type::Map(key, value) => {
                let index = self.reserve(1);
                self.known.insert(ty.clone(), index);
                let keys = self.array(&Type::Array(key.clone()));
                let values = self.array(&Type::Array(value.clone()));
                let slots = match self.slots {
                    Some(slots) => slots,
                    None => {
                        let slots = self.reserve(1);
                        self.fill(slots, array(StorageType::Val(ValType::I32)));
                        *self.slots.insert(slots)
                    }
                };
                let flag = field(ValType::I32, true);
                let fields = vec![
                    flag,
                    flag,
                    field(reference(keys.backing), true),
                    field(reference(values.backing), true),
                    field(reference(slots), true),
                    // Bytes, as in a String.
                    field(reference(self.string), true),
                    flag,
                ];
                // Like an array, so that `length` works the same way.
                self.fill(index, structure(fields, true, Some(self.any_array)));
                let info = MapInfo {
                    ty: index,
                    keys,
                    values,
                    slots,
                };
                self.maps.insert(ty.clone(), info);
            }
            Type::MapEntry(key, value) => {
                let index = self.reserve(1);
                self.known.insert(ty.clone(), index);
                let (fields, places) = self.fields([&**key, &**value].into_iter(), 0, false);
                self.fill(index, structure(fields, true, None));
                let info = EntryInfo {
                    ty: index,
                    fields: [places[0], places[1]],
                };
                self.entries.insert(ty.clone(), info);
            }
            Type::Struct(id) => {
                let index = self.reserve(1);
                self.known.insert(ty.clone(), index);
                let program = self.program;
                let types = program.structs[id.0].fields.iter().map(|field| &field.ty);
                let (fields, places) = self.fields(types, 1, true);
                let mut all = vec![field(ValType::I32, true)];
                all.extend(fields);
                self.fill(index, structure(all, true, None));
                let info = StructInfo {
                    ty: index,
                    fields: places,
                };
                self.structs.insert(*id, Rc::new(info));
            }
            Type::Option(_) | Type::Result(..) | Type::Enum(_) => {
                let types = self.variant_types(ty);
                let base = self.reserve(1 + types.len() as u32);
                self.known.insert(ty.clone(), base);
                let tag = field(ValType::I32, false);
                self.fill(base, structure(vec![tag], false, None));
                let mut variants = Vec::new();
                for (number, types) in types.into_iter().enumerate() {
                    let index = base + 1 + number as u32;
                    let (fields, places) = self.fields(types.iter(), 1, false);
                    let mut all = vec![tag];
                    all.extend(fields);
                    self.fill(index, structure(all, true, Some(base)));
                    variants.push(VariantInfo {
                        ty: index,
                        types,
                        fields: places,
                    });
                }
                let info = EnumInfo { base, variants };
                self.enums.insert(ty.clone(), Rc::new(info));
            }
            Type::Function(params, result) => {
                let code = self.reserve(2);
                self.known.insert(ty.clone(), code + 1);
                let mut values = vec![reference(code + 1)];
                values.extend(params.iter().filter_map(|param| self.value(param)));
                let signature = (values, self.value(result));
                self.fill(code, function(&signature));
                let fields = vec![field(reference(code), false)];
                self.fill(code + 1, structure(fields, false, None));
                let info = FunctionInfo {
                    ty: code + 1,
                    code,
                    params: params.clone(),
                    result: (**result).clone(),
                };
                self.functions.insert(ty.clone(), Rc::new(info));
            }
            _ => unreachable!("values of the type {ty:?} are no objects"),
        }
        self.known[ty]
    }

    /// The fields for values of these types, the first one with the number
    /// `first`, and for each type where its value went.
    fn fields<'t>(
        &mut self,
        types: impl Iterator<Item = &'t Type>,
        first: u32,
        mutable: bool,
    ) -> (Vec<FieldType>, Vec<Option<(u32, ValType)>>) {
        let mut fields = Vec::new();
        let mut places = Vec::new();
        for ty in types {
            let value = self.value(ty);
            places.push(value.map(|value| (first + fields.len() as u32, value)));
            fields.extend(value.map(|value| field(value, mutable)));
        }
        (fields, places)
    }

    fn reserve(&mut self, count: u32) -> u32 {
        let index = self.first + self.types.len() as u32;
        self.types.resize(self.types.len() + count as usize, None);
        index
    }

    fn fill(&mut self, index: u32, ty: SubType) {
        self.types[(index - self.first) as usize] = Some(ty);
    }

    /// All types as one group.
    pub fn section(&self) -> TypeSection {
        let mut section = TypeSection::new();
        let types = self.types.iter().cloned();
        let types: Vec<SubType> = types.map(|ty| ty.expect("every type is filled")).collect();
        section.ty().rec(types);
        section
    }
}

fn field(ty: ValType, mutable: bool) -> FieldType {
    FieldType {
        element_type: StorageType::Val(ty),
        mutable,
    }
}

fn subtype(inner: CompositeInnerType, is_final: bool, parent: Option<u32>) -> SubType {
    SubType {
        is_final,
        supertype_idxs: parent.into_iter().collect(),
        composite_type: CompositeType {
            inner,
            shared: false,
            descriptor: None,
            describes: None,
        },
    }
}

fn structure(fields: Vec<FieldType>, is_final: bool, parent: Option<u32>) -> SubType {
    let fields = fields.into_boxed_slice();
    let inner = CompositeInnerType::Struct(StructType { fields });
    subtype(inner, is_final, parent)
}

fn array(item: StorageType) -> SubType {
    let item = FieldType {
        element_type: item,
        mutable: true,
    };
    subtype(CompositeInnerType::Array(ArrayType(item)), true, None)
}

fn function(signature: &Signature) -> SubType {
    let ty = FuncType::new(signature.0.iter().copied(), signature.1);
    subtype(CompositeInnerType::Func(ty), true, None)
}
