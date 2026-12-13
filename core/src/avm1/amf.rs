use crate::avm1::{Activation, Attribute, NativeObject, Object, Value};
use crate::string::AvmString;
use flash_lso::amf0::read::{AMF0_REFERENCE_ID_BASE, AMF0Decoder};
use flash_lso::amf0::writer::{Amf0Writer, CacheKey, ObjWriter};
use flash_lso::types::{ClassDefinition, Element, ObjectId, Reference, Value as AmfValue};
use ruffle_macros::istr;
use std::collections::BTreeMap;
use std::rc::Rc;

/// AMF0 serializes an object as a TypedObject if its constructor has a class
/// name registered through `Object.registerClass`; otherwise it serializes it as
/// an anonymous object. The registered name is written as the AMF0 class name.
/// Flash determines this name by resolving the object's constructor, avoiding
/// prototype-chain modifications and accessor invocation. This mirrors that
/// behavior by locating the constructor and looking up its registered class name.
fn object_class_name<'gc>(
    activation: &mut Activation<'_, 'gc>,
    object: Object<'gc>,
) -> Option<String> {
    let constructor_key = istr!("constructor");
    let magic_constructor_key = istr!("__constructor__");
    // 1. Check for a mutated local 'constructor' property first.
    // 2. Fall back to the hidden '__constructor__' property (which may be inherited).
    // ASSetPropFlags attributes have no effect on typed object resolution.
    // Instead, as done here, we must look up "constructor"/"__constructor__ directly.
    let ctor = if object.has_own_property(activation, constructor_key) {
        if object.has_own_virtual(activation, constructor_key) {
            None
        } else {
            object.get(constructor_key, activation).ok()
        }
    } else {
        object.get_stored_property(activation, magic_constructor_key)
    };

    match ctor {
        Some(Value::Object(ctor_obj)) => activation
            .context
            .avm1
            .get_class_name_by_constructor(activation.swf_version(), ctor_obj)
            .map(|class_name| class_name.to_utf8_lossy().into_owned()),
        _ => None,
    }
}

/// Serialize AMF data in NetConnection.addHeader, NetConnection.call, and LocalConnection.send
pub fn serialize<'gc>(activation: &mut Activation<'_, 'gc>, value: Value<'gc>) -> AmfValue {
    match value {
        Value::Undefined => AmfValue::Undefined,
        Value::Null => AmfValue::Null,
        Value::Bool(bool) => AmfValue::Bool(bool),
        Value::Number(number) => AmfValue::Number(number),
        Value::String(string) => AmfValue::String(string.to_string()),
        Value::Object(object) => {
            if object.as_display_object().is_some() {
                AmfValue::Undefined
            } else if let NativeObject::Array(_) = object.native() {
                serialize_array(activation, object)
            } else if let Some(xml_node) = object.as_xml_node() {
                let string = xml_node
                    .into_string(activation)
                    .expect("Failed to convert xml to string in SharedObject");
                AmfValue::XML(string.to_utf8_lossy().into_owned(), true)
            } else if let NativeObject::Date(date) = object.native() {
                AmfValue::Date(date.get().time(), None)
            } else {
                let class_def =
                    object_class_name(activation, object).map(ClassDefinition::default_with_name);
                let elements = serialize_object_properties(activation, object);
                AmfValue::Object(ObjectId::INVALID, elements, class_def)
            }
        }
        Value::MovieClip(_) => AmfValue::Undefined,
    }
}

/// Serialize an Object in NetConnection or LocalConnection
fn serialize_object_properties<'gc>(
    activation: &mut Activation<'_, 'gc>,
    object: Object<'gc>,
) -> Vec<Element> {
    // Timffle: on the wire Flash numbers AMF0 references like the specification's
    // table (objects, arrays, dates and XML; the serialized object itself is
    // number 0), not every value like a shared object (`avm1/amf0_serde_suite`:
    // a self-reference after 12 nested objects, a date and an XML is 15).
    let mut w = Amf0Writer::without_primitive_references(1);
    // Timffle: on the wire (NetConnection, LocalConnection) Flash writes nested arrays
    // that only have index properties as AMF0 strict arrays, like top-level ones.
    recursive_serialize_inner(activation, object, &mut w, true);
    w.commit_lso("root").into_iter().collect()
}

/// Serialize an array for NetConnection and LocalConnection
fn serialize_array<'gc>(activation: &mut Activation<'_, 'gc>, array: Object<'gc>) -> AmfValue {
    let mut length = array.length(activation).unwrap_or(0).max(0) as usize;
    let keys = array.get_keys(activation, false);

    // Flash treats any numeric key as an array element. If a numeric key
    // exceeds the current length, it expands the array's serialization length.
    for key in &keys {
        if let Ok(index) = key.to_utf8_lossy().parse::<usize>() {
            length = length.max(index + 1);
        }
    }

    let mut has_custom_properties = false;
    let mut associative = Vec::new();

    // Flash expects insertion order for these properties
    for key in keys.into_iter().rev() {
        // A property is "custom" if it is entirely non-numeric
        if key.to_utf8_lossy().parse::<usize>().is_err() {
            has_custom_properties = true;
        }

        let prop_value = array.get(key, activation).unwrap_or(Value::Undefined);
        let value = serialize(activation, prop_value);
        associative.push(Element::new(key.to_string(), Rc::new(value)));
    }
    if has_custom_properties {
        // Mixed Array: Has true non-numeric keys
        AmfValue::ECMAArray(ObjectId::INVALID, Vec::new(), associative, length as u32)
    } else {
        // Pure Dense Array: Pad holes with Undefined to maintain contiguous indices
        let mut dense = Vec::with_capacity(length);
        for i in 0..length {
            let elem_name = AvmString::new_utf8(activation.gc(), i.to_string());
            let prop_value = array.get(elem_name, activation).unwrap_or(Value::Undefined);
            let value = serialize(activation, prop_value);
            dense.push(Rc::new(value));
        }
        // Output as a StrictArray.
        AmfValue::StrictArray(ObjectId::INVALID, dense)
    }
}

/// Helper to serialize a specific value into the ObjWriter cache architecture.
fn serialize_value_to_writer<'gc>(
    activation: &mut Activation<'_, 'gc>,
    name: &str,
    elem: Value<'gc>,
    writer: &mut dyn ObjWriter<'_>,
    wire: bool,
) {
    match elem {
        Value::Object(o) => {
            if o.as_function().is_some() {
                // Flash entirely skips functions during object serialization
            } else if o.as_display_object().is_some() {
                writer.undefined(name)
            } else if let NativeObject::Array(_) = o.native()
                && wire
                && let Some(length) = strict_array_length(activation, o)
            {
                // Timffle: a nested array whose properties are all indices below its
                // `length` goes on the wire as a strict array, holes as `undefined`
                // (Flash Player's NetConnection bytes, `avm1/amf_array_serialization`,
                // `avm1/amf0_serde_suite`). Shared objects keep ECMA arrays, as Flash's .sol.
                let (sw, token) = writer.strict_array(CacheKey::from_ptr(o.as_ptr()));
                if let Some(mut sw) = sw {
                    for i in 0..length {
                        let key = AvmString::new_utf8(activation.gc(), i.to_string());
                        let value = if !o.has_own_property(activation, key)
                            || o.is_property_virtual(activation, key)
                        {
                            Value::Undefined
                        } else {
                            o.get(key, activation).unwrap_or(Value::Undefined)
                        };
                        serialize_value_to_writer(activation, "", value, &mut sw, wire);
                    }
                    sw.commit(name);
                } else {
                    writer.reference(name, token);
                }
            } else if let NativeObject::Array(_) = o.native() {
                let (aw, token) = writer.array(CacheKey::from_ptr(o.as_ptr()));

                if let Some(mut aw) = aw {
                    recursive_serialize_inner(activation, o, &mut aw, wire);

                    // TODO: What happens if an exception is thrown here?
                    let length = o
                        .length(activation)
                        .expect("Failed to get length for SharedObject array");

                    aw.commit(name, length as u32);
                } else {
                    writer.reference(name, token);
                }
            } else if let Some(xml_node) = o.as_xml_node() {
                // TODO: What happens if an exception is thrown here?
                let string = xml_node
                    .into_string(activation)
                    .expect("Failed to convert xml to string in SharedObject");
                writer.xml(name, string.to_utf8_lossy().as_ref(), true)
            } else if let NativeObject::Date(date) = o.native() {
                writer.date(name, date.get().time(), None)
            } else {
                let key = CacheKey::from_ptr(o.as_ptr());

                if let Some(class_name) = object_class_name(activation, o) {
                    let (ow, token) = writer.typed_object(&class_name, key);
                    if let Some(mut ow) = ow {
                        recursive_serialize_inner(activation, o, &mut ow, wire);
                        ow.commit(name);
                    } else {
                        writer.reference(name, token);
                    }
                } else {
                    let (ow, token) = writer.object(key);
                    if let Some(mut ow) = ow {
                        recursive_serialize_inner(activation, o, &mut ow, wire);
                        ow.commit(name);
                    } else {
                        writer.reference(name, token);
                    }
                }
            }
        }
        Value::Number(f) => writer.number(name, f),
        Value::String(s) => writer.string(name, s.to_utf8_lossy().as_ref()),
        Value::Undefined | Value::MovieClip(_) => writer.undefined(name),
        Value::Null => writer.null(name),
        Value::Bool(b) => writer.bool(name, b),
    }
}

/// Serialize an Object and any children to a JSON object
/// Used to serialize objects for NetConnection and LocalConnection Flash Remoting
/// As well as for SharedObject LSO
pub fn recursive_serialize<'gc>(
    activation: &mut Activation<'_, 'gc>,
    obj: Object<'gc>,
    writer: &mut dyn ObjWriter<'_>,
) {
    recursive_serialize_inner(activation, obj, writer, false)
}

/// Timffle: the length to write a nested array with as an AMF0 strict array, or
/// `None` when it has a property that is not an index below its `length`.
fn strict_array_length<'gc>(
    activation: &mut Activation<'_, 'gc>,
    array: Object<'gc>,
) -> Option<usize> {
    let length = array.length(activation).ok()?.max(0) as usize;
    for key in array.get_keys(activation, false) {
        let key = key.to_utf8_lossy();
        let index = key.parse::<usize>().ok()?;
        // The key must be the canonical spelling of the index: `parse` also
        // accepts a leading `+` and leading zeros. (Checked on the key itself:
        // spelling the index again allocated a string per element.)
        let canonical = !key.starts_with('+') && (key.len() == 1 || !key.starts_with('0'));
        if index >= length || !canonical {
            return None;
        }
    }
    Some(length)
}

/// `recursive_serialize`; `wire` is set for NetConnection and LocalConnection data.
fn recursive_serialize_inner<'gc>(
    activation: &mut Activation<'_, 'gc>,
    obj: Object<'gc>,
    writer: &mut dyn ObjWriter<'_>,
    wire: bool,
) {
    // Reversed to match flash player ordering
    // Note that because get_keys can recurse, this may result in an OS stack overflow
    // This is still better than Flash's behavior, which results in a memory leak/crash
    for element_name in obj.get_keys(activation, false).into_iter().rev() {
        let elem = if obj.is_property_virtual(activation, element_name) {
            // Flash never evaluates getters during AMF serialization;
            // it serializes them as `undefined` (0x06).
            Value::Undefined
        } else {
            // Not a getter, safe to retrieve
            match obj.get(element_name, activation) {
                Ok(val) => val,
                Err(_) => continue,
            }
        };

        let name = element_name.to_utf8_lossy();
        serialize_value_to_writer(activation, name.as_ref(), elem, writer, wire);
    }
}

/// Timffle: the objects deserialized so far, for resolving AMF0 references.
///
/// `by_reference` is keyed by the decoder's own numbering of the values it read (every
/// value counts, the way Flash Player's AVM1 shared object writer numbers them, see
/// `shared_object_self_ref`); `by_id` is keyed by the `ObjectId` the value carries, which
/// for AMF0 complex objects is their index in the specification's reference table (complex
/// objects only), the numbering a value tree handed over in memory by the AVM2 serializer
/// (a `LocalConnection` call from AVM2) uses.
#[derive(Default)]
pub struct ReferenceCache<'gc> {
    by_reference: BTreeMap<Reference, Value<'gc>>,
    by_id: BTreeMap<ObjectId, Value<'gc>>,
}

impl<'gc> ReferenceCache<'gc> {
    fn insert(&mut self, lso: &AMF0Decoder, val: &AmfValue, v: Value<'gc>) {
        if let Some(reference) = lso.as_reference(val) {
            self.by_reference.insert(reference, v);
        }
        if let AmfValue::Object(id, ..)
        | AmfValue::ECMAArray(id, ..)
        | AmfValue::StrictArray(id, ..) = val
            && *id != ObjectId::INVALID
        {
            self.by_id.insert(*id, v);
        }
    }

    fn get(&self, reference: Reference) -> Option<Value<'gc>> {
        self.by_reference
            .get(&reference)
            .or_else(|| {
                self.by_id
                    .get(&ObjectId(AMF0_REFERENCE_ID_BASE + i64::from(reference.0)))
            })
            .copied()
    }
}

/// Deserialize a AmfValue to a Value
pub fn deserialize_value<'gc>(
    activation: &mut Activation<'_, 'gc>,
    val: &AmfValue,
    lso: &AMF0Decoder,
    reference_cache: &mut ReferenceCache<'gc>,
) -> Value<'gc> {
    match val {
        AmfValue::Null => Value::Null,
        AmfValue::Undefined => Value::Undefined,
        AmfValue::Number(f) => (*f).into(),
        AmfValue::String(s) => Value::String(AvmString::new_utf8(activation.gc(), s)),
        AmfValue::Bool(b) => (*b).into(),
        AmfValue::ECMAArray(_, _, associative, len) => {
            let array_constructor = activation.prototypes().array_constructor;
            if let Ok(Value::Object(obj)) =
                array_constructor.construct(activation, &[(*len).into()])
            {
                let v: Value<'gc> = obj.into();

                // This should always be valid, but lets be sure
                reference_cache.insert(lso, val, v);

                for entry in associative {
                    let value = deserialize_value(activation, entry.value(), lso, reference_cache);

                    if let Ok(i) = entry.name().parse::<i32>() {
                        obj.set_element(activation, i, value).unwrap();
                    } else {
                        obj.define_value(
                            activation.gc(),
                            AvmString::new_utf8(activation.gc(), &entry.name),
                            value,
                            Attribute::empty(),
                        );
                    }
                }

                v
            } else {
                Value::Undefined
            }
        }
        AmfValue::StrictArray(_, values) => {
            let array_constructor = activation.prototypes().array_constructor;
            let obj = array_constructor
                .construct(activation, &[Value::from_usize_lossy(values.len())])
                .expect("AVM1 Array constructor should be infallible")
                .as_object(activation)
                .expect("AVM1 Array constructor should return an object");

            let v: Value<'gc> = obj.into();
            reference_cache.insert(lso, val, v);

            for (i, item) in values.iter().enumerate() {
                let value = deserialize_value(activation, item, lso, reference_cache);
                obj.set_element(activation, i as i32, value).unwrap();
            }

            v
        }

        AmfValue::Object(_, elements, _) => {
            // Deserialize Object
            let obj = Object::new(
                &activation.context.strings,
                Some(activation.prototypes().object),
            );

            let v: Value<'gc> = obj.into();

            // This should always be valid, but lets be sure
            reference_cache.insert(lso, val, v);

            for entry in elements {
                let value = deserialize_value(activation, entry.value(), lso, reference_cache);
                let name = AvmString::new_utf8(activation.gc(), &entry.name);
                obj.define_value(activation.gc(), name, value, Attribute::empty());
            }

            v
        }
        AmfValue::Date(time, _) => {
            let date_proto = activation.prototypes().date_constructor;

            if let Ok(Value::Object(obj)) = date_proto.construct(activation, &[(*time).into()]) {
                Value::Object(obj)
            } else {
                Value::Undefined
            }
        }
        AmfValue::XML(content, _) => {
            let xml_proto = activation.prototypes().xml_constructor;

            if let Ok(Value::Object(obj)) = xml_proto.construct(
                activation,
                &[Value::String(AvmString::new_utf8(activation.gc(), content))],
            ) {
                Value::Object(obj)
            } else {
                Value::Undefined
            }
        }
        AmfValue::Reference(x) => {
            // This should always be a valid reference, but a "bad" file could create an invalid one
            // In that case we will just assume undefined
            reference_cache.get(*x).unwrap_or(Value::Undefined)
        }
        _ => Value::Undefined,
    }
}
