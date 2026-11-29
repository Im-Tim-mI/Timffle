//! `flash.display.DisplayObject` builtin/prototype

use crate::avm2::StageObject;
use crate::avm2::activation::Activation;
use crate::avm2::error::{
    Error2004Type, make_error_2004, make_error_2005, make_error_2007, make_error_2008,
    make_error_2078,
};
use crate::avm2::filters::FilterAvm2Ext;
use crate::avm2::function::FunctionArgs;
use crate::avm2::globals::flash::geom::transform::color_transform_from_transform_object;
use crate::avm2::globals::flash::geom::transform::matrix_from_transform_object;
use crate::avm2::globals::flash::geom::transform::matrix3d_from_transform_object;
use crate::avm2::globals::slots::flash_display_shader as shader_slots;
use crate::avm2::globals::slots::flash_geom_point as point_slots;
use crate::avm2::globals::slots::flash_geom_rectangle as rectangle_slots;
use crate::avm2::globals::slots::flash_geom_vector_3d as vector3d_slots;
use crate::avm2::object::{Object, TObject as _};
use crate::avm2::parameters::ParametersExt;
use crate::avm2::value::Value;
use crate::avm2::{ArrayObject, ArrayStorage};
use crate::avm2::{ClassObject, Error};
use crate::avm2_stub_getter;
use crate::context::UpdateContext;
use crate::display_object::BoundsMode;
use crate::ecma_conversions::round_to_even;
use crate::prelude::*;
use crate::string::AvmString;
use crate::types::{Degrees, Percent};
use crate::vminterface::Instantiator;
use ruffle_render::blend::ExtendedBlendMode;
use ruffle_render::filters::Filter;
use std::str::FromStr;

/// Initializes a DisplayObject created from ActionScript.
/// This should be called from the AVM2 class's native allocator
/// (e.g. `sprite_allocator`)
pub fn initialize_for_allocator<'gc>(
    context: &mut UpdateContext<'gc>,
    dobj: DisplayObject<'gc>,
    class: ClassObject<'gc>,
) -> StageObject<'gc> {
    let obj = StageObject::for_display_object(context.gc(), dobj, class);
    dobj.set_placed_by_avm2_script(true);
    dobj.set_object2(context, obj);

    // [NA] Should these run for everything?
    dobj.post_instantiation(context, None, Instantiator::Avm2, false);
    dobj.enter_frame(context);
    dobj.construct_frame(context);

    // Movie clips created from ActionScript skip the next enterFrame,
    // and consequently are observed to have their currentFrame lag one
    // frame behind objects placed by the timeline (even if they were
    // both placed in the same frame to begin with).
    dobj.base().set_skip_next_enter_frame(true);
    dobj.on_construction_complete(context);

    obj
}

/// Implements `alpha`'s getter.
pub fn get_alpha<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.alpha().into());
    }

    Ok(Value::Undefined)
}

/// Implements `alpha`'s setter.
pub fn set_alpha<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let new_alpha = args.get_f64(0);
        dobj.set_alpha(new_alpha);
    }

    Ok(Value::Undefined)
}

/// Implements `height`'s getter.
pub fn get_height<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.height().into());
    }

    Ok(Value::Undefined)
}

/// Implements `height`'s setter.
pub fn set_height<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let new_height = args.get_f64(0);
        if new_height >= 0.0 {
            dobj.set_height(activation.context, new_height);
        }
    }

    Ok(Value::Undefined)
}

/// Implements `scale9Grid`'s getter.
pub fn get_scale9grid<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    // Timffle: real 9-slice rendering lives in display_object.rs
    // (`render_self_with_scaling_grid`), so this is no longer a stub.
    // Flash Player 32 reports x, y, width and height each truncated toward
    // zero to whole pixels (10.5 -> 10, -20.5 -> -20, 25.6 -> 25, a negative
    // height of -0.75 -> 0), also for a grid the setter rejected
    // (`scale9grid_members`).
    if let Some(dobj) = this.as_display_object() {
        let rect = dobj.scaling_grid();
        if !rect.is_valid() {
            return Ok(Value::Null);
        }
        let whole = |v: f64| v.trunc() + 0.0;
        let args = &[
            whole(rect.x_min.to_pixels()).into(),
            whole(rect.y_min.to_pixels()).into(),
            whole(rect.width().to_pixels()).into(),
            whole(rect.height().to_pixels()).into(),
        ];
        return activation
            .avm2()
            .classes()
            .rectangle
            .construct(activation, args);
    }

    Ok(Value::Undefined)
}

/// Implements `scale9Grid`'s setter.
pub fn set_scale9grid<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    // Timffle: the rules Flash Player 32 applies (`scale9grid_members`):
    // - The grid must lie strictly inside the object's own content: the
    //   object's own drawing plus, for each direct child, that child's own
    //   drawing in the child's coordinates (Flash ignores the child's
    //   position, scale and rotation, and does not look at grandchildren),
    //   fills only, strokes do not count. Touching an edge is outside.
    // - Width and height must be above zero.
    // - Otherwise ArgumentError #2004 is thrown, yet the rectangle is stored:
    //   the getter reports it, and the object is no longer 9-sliced (an
    //   earlier valid grid is replaced too).
    // `null` clears the grid. The rendering half is in display_object.rs
    // (`render_self_with_scaling_grid`).
    if let Some(dobj) = this.as_display_object() {
        let Some(rect) = args.try_get_object(0) else {
            dobj.set_scaling_grid(Rectangle::default());
            return Ok(Value::Undefined);
        };
        // Twips precision (a width of 0.05 is one twip and is accepted), not
        // the whole pixels `object_to_rectangle` rounds to for scrollRect.
        let [x, y, width, height] = [
            rectangle_slots::X,
            rectangle_slots::Y,
            rectangle_slots::WIDTH,
            rectangle_slots::HEIGHT,
        ]
        .map(|slot| Twips::from_pixels(rect.get_slot(slot).as_f64()));
        let rect = Rectangle {
            x_min: x,
            y_min: y,
            x_max: x + width,
            y_max: y + height,
        };
        let mut content = dobj.self_bounds(BoundsMode::ScriptWithoutStrokes);
        if let Some(container) = dobj.as_container() {
            for child in container.iter_render_list() {
                content = content.union(&child.self_bounds(BoundsMode::ScriptWithoutStrokes));
            }
        }
        let fits = content.is_valid()
            && rect.x_max > rect.x_min
            && rect.y_max > rect.y_min
            && rect.x_min > content.x_min
            && rect.y_min > content.y_min
            && rect.x_max < content.x_max
            && rect.y_max < content.y_max;
        if !fits {
            dobj.set_rejected_scaling_grid(rect);
            return Err(make_error_2004(activation, Error2004Type::ArgumentError));
        }
        dobj.set_scaling_grid(rect);
    }

    Ok(Value::Undefined)
}

/// Implements `scaleY`'s getter.
pub fn get_scale_y<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.scale_y().unit().into());
    }

    Ok(Value::Undefined)
}

/// Implements `scaleY`'s setter.
pub fn set_scale_y<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let new_scale = args.get_f64(0);
        dobj.set_scale_y(Percent::from_unit(new_scale));
    }

    Ok(Value::Undefined)
}

/// Implements `width`'s getter.
pub fn get_width<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.width().into());
    }

    Ok(Value::Undefined)
}

/// Implements `width`'s setter.
pub fn set_width<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let new_width = args.get_f64(0);
        if new_width >= 0.0 {
            dobj.set_width(activation.context, new_width);
        }
    }

    Ok(Value::Undefined)
}

/// Implements `scaleX`'s getter.
pub fn get_scale_x<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.scale_x().unit().into());
    }

    Ok(Value::Undefined)
}

/// Implements `scaleX`'s setter.
pub fn set_scale_x<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let new_scale = args.get_f64(0);
        dobj.set_scale_x(Percent::from_unit(new_scale));
    }

    Ok(Value::Undefined)
}

pub fn get_filters<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let array = dobj
            .filters()
            .iter()
            .map(|f| f.as_avm2_object(activation))
            .collect::<Result<ArrayStorage<'gc>, Error<'gc>>>()?;
        return Ok(ArrayObject::from_storage(activation.context, array).into());
    }
    Ok(ArrayObject::empty(activation.context).into())
}

pub fn set_filters<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let new_filters = args.try_get_object(0);

        if let Some(new_filters) = new_filters {
            if let Some(filters_storage) = new_filters.as_array_storage() {
                let filter_class_object = activation.avm2().classes().bitmapfilter;
                let filter_class = filter_class_object.inner_class_definition();
                let mut filter_vec = Vec::with_capacity(filters_storage.length());

                for filter in filters_storage.iter().flatten() {
                    if !filter.is_of_type(filter_class) {
                        return Err(make_error_2005(activation, 0, "Filter"));
                    }

                    let filter_object = filter
                        .as_object()
                        .expect("BitmapFilter value should be Object");
                    filter_vec.push(Filter::from_avm2_object(activation, filter_object)?);
                }

                dobj.set_filters(filter_vec.into_boxed_slice());
            }
        } else {
            dobj.set_filters(Default::default());
        }
    }

    Ok(Value::Undefined)
}

/// Implements `x`'s getter.
pub fn get_x<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.x().to_pixels().into());
    }

    Ok(Value::Undefined)
}

/// Implements `x`'s setter.
pub fn set_x<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let x = args.get_f64(0);
        dobj.set_x(Twips::from_pixels(x));
    }

    Ok(Value::Undefined)
}

/// Implements `y`'s getter.
pub fn get_y<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.y().to_pixels().into());
    }

    Ok(Value::Undefined)
}

/// Implements `y`'s setter.
pub fn set_y<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let y = args.get_f64(0);
        dobj.set_y(Twips::from_pixels(y));
    }

    Ok(Value::Undefined)
}

pub fn get_z<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.z().into());
    }
    Ok(Value::Undefined)
}

pub fn set_z<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let z = args.get_f64(0);
        dobj.set_z(z);
    }
    Ok(Value::Undefined)
}

fn changed_3d<'gc>(dobj: DisplayObject<'gc>) {
    if let Some(parent) = dobj.parent() {
        // Self-transform changes are automatically handled,
        // we only want to inform ancestors to avoid unnecessary invalidations for tx/ty
        parent.invalidate_cached_bitmap();
    }
}

pub fn get_rotation_x<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dobj) = this.as_object().and_then(|o| o.as_display_object()) {
        return Ok(dobj.base().rotation_x().into());
    }
    Ok(Value::Undefined)
}

pub fn set_rotation_x<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dobj) = this.as_object().and_then(|o| o.as_display_object()) {
        dobj.base().set_rotation_x(args.get_f64(0));
        changed_3d(dobj);
    }
    Ok(Value::Undefined)
}

pub fn get_rotation_y<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dobj) = this.as_object().and_then(|o| o.as_display_object()) {
        return Ok(dobj.base().rotation_y().into());
    }
    Ok(Value::Undefined)
}

pub fn set_rotation_y<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dobj) = this.as_object().and_then(|o| o.as_display_object()) {
        dobj.base().set_rotation_y(args.get_f64(0));
        changed_3d(dobj);
    }
    Ok(Value::Undefined)
}

pub fn get_rotation_z<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dobj) = this.as_object().and_then(|o| o.as_display_object()) {
        return Ok(dobj.base().rotation_z().into());
    }
    Ok(Value::Undefined)
}

pub fn set_rotation_z<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dobj) = this.as_object().and_then(|o| o.as_display_object()) {
        // `rotationZ` makes the object 3D, unlike `rotation`
        dobj.base().set_rotation_z(args.get_f64(0));
        changed_3d(dobj);
    }
    Ok(Value::Undefined)
}

pub fn get_scale_z<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dobj) = this.as_object().and_then(|o| o.as_display_object()) {
        return Ok(dobj.base().scale_z().into());
    }
    Ok(Value::Undefined)
}

pub fn set_scale_z<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    if let Some(dobj) = this.as_object().and_then(|o| o.as_display_object()) {
        dobj.base().set_scale_z(args.get_f64(0));
        changed_3d(dobj);
    }
    Ok(Value::Undefined)
}

/// Implements `rotation`'s getter.
pub fn get_rotation<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let rot: f64 = dobj.rotation().into();
        let rem = rot % 360.0;

        if rem <= 180.0 {
            return Ok(rem.into());
        } else {
            return Ok((rem - 360.0).into());
        }
    }

    Ok(Value::Undefined)
}

/// Implements `rotation`'s setter.
pub fn set_rotation<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let mut new_rotation = args.get_f64(0);

        // Normalize into the range of [-180, 180].
        new_rotation %= 360.0;
        if new_rotation < -180.0 {
            new_rotation += 360.0
        } else if new_rotation > 180.0 {
            new_rotation -= 360.0
        }

        dobj.set_rotation(Degrees::from(new_rotation));
    }

    Ok(Value::Undefined)
}

/// Implements `name`'s getter.
pub fn get_name<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        if let Some(name) = dobj.name() {
            return Ok(name.into());
        } else {
            // The `Stage` is the only DisplayObject that can be accessed in
            // AVM2 that has a `None` name
            assert!(matches!(dobj, DisplayObject::Stage(_)));
            return Ok(Value::Null);
        }
    }

    Ok(Value::Undefined)
}

/// Implements `name`'s setter.
pub fn set_name<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let new_name = args.get_string(activation, 0);

        if dobj.instantiated_by_timeline() {
            return Err(make_error_2078(activation));
        }

        dobj.set_name(activation.gc(), new_name);
    }

    Ok(Value::Undefined)
}

/// Implements `parent`.
pub fn get_parent<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj
            .avm2_parent()
            .map(|parent| parent.object2_or_null())
            .unwrap_or(Value::Null));
    }

    Ok(Value::Undefined)
}

/// Implements `root`.
pub fn get_root<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj
            .avm2_root()
            .map(|root| root.object2_or_null())
            .unwrap_or(Value::Null));
    }

    Ok(Value::Undefined)
}

/// Implements `stage`.
pub fn get_stage<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj
            .avm2_stage(activation.context)
            .map(|stage| stage.object2_or_null())
            .unwrap_or(Value::Null));
    }

    Ok(Value::Undefined)
}

/// Implements `visible`'s getter.
pub fn get_visible<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.visible().into());
    }

    Ok(Value::Undefined)
}

/// Implements `visible`'s setter.
pub fn set_visible<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let new_visible = args.get_bool(0);

        dobj.set_visible(activation.context, new_visible);
    }

    Ok(Value::Undefined)
}

/// Implements `metaData`'s getter.
pub fn get_meta_data<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    avm2_stub_getter!(activation, "flash.display.DisplayObject", "metaData");
    if let Some(dobj) = this.as_display_object() {
        return Ok(dobj.meta_data().map_or(Value::Null, Value::Object));
    }

    Ok(Value::Undefined)
}

/// Implements `metaData`'s setter.
pub fn set_meta_data<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let obj = args.get_object(activation, 0, "metaData")?;
        dobj.set_meta_data(activation.gc(), obj);
    }

    Ok(Value::Undefined)
}

/// Implements `mouseX`.
pub fn get_mouse_x<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let local_mouse = dobj.local_mouse_position(activation.context);
        return Ok(local_mouse.x.to_pixels().into());
    }

    Ok(Value::Undefined)
}

/// Implements `mouseY`.
pub fn get_mouse_y<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let local_mouse = dobj.local_mouse_position(activation.context);
        return Ok(local_mouse.y.to_pixels().into());
    }

    Ok(Value::Undefined)
}

/// Implements `hitTestPoint`.
pub fn hit_test_point<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let x = args.get_f64(0);
        let y = args.get_f64(1);
        let shape_flag = args.get_bool(2);

        let avm_root = dobj.avm2_root();
        let is_player_root = match avm_root {
            // We can detect the root of the player by the fact that it doesn't have a loader.
            Some(root) => root
                .loader_info()
                .and_then(|loader_info_obj| loader_info_obj.loader())
                .is_none(),
            None => false,
        };

        let local = Point::from_pixels(x, y);
        let global = if is_player_root {
            // If this root is the root of the player, match avm1 hitTest behavior and treat the
            // input as root-relative coordinates (even if no longer a direct child of the stage)
            avm_root.unwrap().local_to_global(local)
        } else {
            // Otherwise, the docs are truthful and the coordinates are relative to the stage
            // (aka nothing for us to do)
            local
        };

        if shape_flag {
            if !dobj.is_on_stage(activation.context) {
                return Ok(false.into());
            }

            return Ok(dobj
                .hit_test_shape(activation.context, global, HitTestOptions::AVM_HIT_TEST)
                .into());
        } else {
            return Ok(dobj.hit_test_bounds(global).into());
        }
    }

    Ok(Value::Undefined)
}

/// Implements `hitTestObject`.
pub fn hit_test_object<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object()
        && let Some(rhs_dobj) = args.get_object(activation, 0, "obj")?.as_display_object()
    {
        return Ok(dobj.hit_test_object(rhs_dobj).into());
    }

    Ok(Value::Undefined)
}

/// Implements `loaderInfo` getter
pub fn get_loader_info<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        // Contrary to the DisplayObject.loaderInfo documentation,
        // Flash Player defines 'loaderInfo' for non-root DisplayObjects.
        // It always returns the LoaderInfo from the root object.
        if let Some(loader_info) = dobj
            .avm2_root()
            .and_then(|root_dobj| root_dobj.loader_info())
        {
            return Ok(loader_info.into());
        }
        return Ok(Value::Null);
    }
    Ok(Value::Undefined)
}

pub fn get_transform<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    activation
        .avm2()
        .classes()
        .transform
        .construct(activation, &[this.into()])
}

pub fn set_transform<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    let transform = args.get_object(activation, 0, "transform")?;

    // FIXME - consider pixel bounds
    let matrix = matrix_from_transform_object(transform);
    let matrix3d = matrix3d_from_transform_object(transform);
    let color_transform = color_transform_from_transform_object(transform);

    let dobj = this.as_display_object().unwrap();
    let base = dobj.base();
    base.set_matrix(matrix);
    if let Some(matrix3d) = matrix3d {
        base.set_matrix3d(Some(matrix3d));
    }
    base.set_color_transform(color_transform);
    if let Some(parent) = dobj.parent() {
        // Self-transform changes are automatically handled,
        // we only want to inform ancestors to avoid unnecessary invalidations for tx/ty
        parent.invalidate_cached_bitmap();
    }

    Ok(Value::Undefined)
}

/// Implements `DisplayObject.blendMode`'s getter.
pub fn get_blend_mode<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let mode = AvmString::new_utf8(activation.gc(), dobj.blend_mode().to_string());
        return Ok(mode.into());
    }
    Ok(Value::Undefined)
}

/// Implements `DisplayObject.blendMode`'s setter.
pub fn set_blend_mode<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let mode = args.get_string_non_null(activation, 0, "blendMode")?;

        if let Ok(mode) = ExtendedBlendMode::from_str(&mode.to_string()) {
            dobj.set_blend_mode(mode);
        } else {
            tracing::error!("Unknown blend mode {}", mode);
            return Err(make_error_2008(activation, "blendMode"));
        }
    }
    Ok(Value::Undefined)
}

fn new_rectangle<'gc>(
    activation: &mut Activation<'_, 'gc>,
    rectangle: Rectangle<Twips>,
) -> Result<Value<'gc>, Error<'gc>> {
    let x = rectangle.x_min.to_pixels();
    let y = rectangle.y_min.to_pixels();
    let width = rectangle.width().to_pixels();
    let height = rectangle.height().to_pixels();
    let args = &[x.into(), y.into(), width.into(), height.into()];
    activation
        .avm2()
        .classes()
        .rectangle
        .construct(activation, args)
}

pub fn get_scroll_rect<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        if dobj.has_scroll_rect() {
            return new_rectangle(activation, dobj.next_scroll_rect());
        } else {
            return Ok(Value::Null);
        }
    }
    Ok(Value::Undefined)
}

pub fn object_to_rectangle<'gc>(object: Object<'gc>) -> Rectangle<Twips> {
    const SLOTS: &[usize] = &[
        rectangle_slots::X,
        rectangle_slots::Y,
        rectangle_slots::WIDTH,
        rectangle_slots::HEIGHT,
    ];

    let mut values = [0.0; 4];
    for (slot, value) in SLOTS.iter().zip(&mut values) {
        *value = object.get_slot(*slot).as_f64();
    }

    let [x, y, width, height] = values;
    Rectangle {
        x_min: Twips::from_pixels_i32(round_to_even(x)),
        y_min: Twips::from_pixels_i32(round_to_even(y)),
        x_max: Twips::from_pixels_i32(round_to_even(x + width)),
        y_max: Twips::from_pixels_i32(round_to_even(y + height)),
    }
}

pub fn set_scroll_rect<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        if let Some(rectangle) = args.try_get_object(0) {
            // Flash only updates the "internal" scrollRect used by `localToLocal` when the next
            // frame is rendered. However, accessing `DisplayObject.scrollRect` from ActionScript
            // will immediately return the updated value.
            //
            // To implement this, our `DisplayObject.scrollRect` ActionScript getter/setter both
            // operate on a `next_scroll_rect` field. Just before we render a DisplayObject, we copy
            // its `next_scroll_rect` to the `scroll_rect` field used for both rendering and
            // `localToGlobal`.
            dobj.set_next_scroll_rect(object_to_rectangle(rectangle));

            dobj.set_has_scroll_rect(true);
        } else {
            dobj.set_has_scroll_rect(false);
        }
    }
    Ok(Value::Undefined)
}

pub fn local_to_global<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let point = args.get_object(activation, 0, "point")?;
        let x = point.get_slot(point_slots::X).as_f64();
        let y = point.get_slot(point_slots::Y).as_f64();

        let local = Point::from_pixels(x, y);
        // Flash Player reports whole pixels for objects that are 3D or inside 3D ones: the quarter pixel value
        // rounded to the nearest integer, ties to even (measured: 214.5 -> 214, 227.5 -> 228, 117.5 -> 118).
        let (gx, gy) = if let Some(f) = dobj.projective_content_to_stage() {
            let (gx, gy) = f.project_unguarded(x, y, 0.0);
            let whole = |v: f64| ((v * 4.0).round_ties_even() / 4.0).round_ties_even();
            (whole(gx), whole(gy))
        } else {
            let global = dobj.local_to_global(local);
            (global.x.to_pixels(), global.y.to_pixels())
        };
        return activation
            .avm2()
            .classes()
            .point
            .construct(activation, &[gx.into(), gy.into()]);
    }

    Ok(Value::Undefined)
}

pub fn global_to_local<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let point = args.get_object(activation, 0, "point")?;
        let x = point.get_slot(point_slots::X).as_f64();
        let y = point.get_slot(point_slots::Y).as_f64();

        let global = Point::from_pixels(x, y);
        let local = dobj.global_to_local(global).unwrap_or(global);
        return activation.avm2().classes().point.construct(
            activation,
            &[local.x.to_pixels().into(), local.y.to_pixels().into()],
        );
    }

    Ok(Value::Undefined)
}

/// Helper method for getting the bounds of a `DisplayObject` in the target
/// space of another `DisplayObject`, using a specific bounds mode. This method
/// is used to implement `DisplayObject.getRect` and `DisplayObject.getBounds`.
fn get_dobj_bounds<'gc>(
    dobj: DisplayObject<'gc>,
    target: DisplayObject<'gc>,
    mode: BoundsMode,
) -> Rectangle<Twips> {
    let bounds = dobj.bounds(mode);
    let mut out_bounds = if DisplayObject::ptr_eq(dobj, target) {
        // Getting the clips bounds in its own coordinate space; no AABB transform needed.
        bounds
    } else if let Some(stage_bounds) = projected_stage_bounds(dobj, mode) {
        // 3D: the bounds of the projection, taken to the target's space
        to_target_space(target, stage_bounds)
    } else {
        // Transform AABB to target space.
        // Calculate the matrix to transform into the target coordinate space, and transform the above AABB.
        // Note that this doesn't produce as tight of an AABB as if we had used `bounds_with_transform` with
        // the final matrix, but this matches Flash's behavior.
        let to_global_matrix = dobj.local_to_global_matrix();
        let to_target_matrix = target.global_to_local_matrix().unwrap_or_default();
        to_target_matrix * to_global_matrix * bounds
    };
    if !out_bounds.is_valid() {
        out_bounds = Rectangle::ZERO;
    }

    out_bounds
}

/// The bounds on the stage of an object that is 3D, or has 3D objects inside, or sits in a 3D parent.
fn projected_stage_bounds<'gc>(
    dobj: DisplayObject<'gc>,
    mode: BoundsMode,
) -> Option<Rectangle<Twips>> {
    let state = dobj.chain_state_to_stage()?;
    let mut saw_3d = state.is_3d();
    let bounds = dobj.bounds_with_chain(&state, mode, &mut saw_3d);
    saw_3d.then_some(bounds)
}

/// The bounding box, in the space of `target`, of a rectangle given on the stage.
fn to_target_space<'gc>(target: DisplayObject<'gc>, rect: Rectangle<Twips>) -> Rectangle<Twips> {
    if !rect.is_valid() || target.as_stage().is_some() {
        return rect;
    }
    let mut out: Option<Rectangle<Twips>> = None;
    for (x, y) in [
        (rect.x_min, rect.y_min),
        (rect.x_min, rect.y_max),
        (rect.x_max, rect.y_min),
        (rect.x_max, rect.y_max),
    ] {
        let Some(point) = target.global_to_local(Point::new(x, y)) else {
            return rect;
        };
        out = Some(match out {
            Some(out) => out.encompass(point),
            None => Rectangle {
                x_min: point.x,
                x_max: point.x,
                y_min: point.y,
                y_max: point.y,
            },
        });
    }
    out.unwrap_or(rect)
}

/// `DisplayObject.local3DToGlobal`: where a 3D point of this object's space shows on the stage.
pub fn local3d_to_global<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let vector = args.get_object(activation, 0, "point3d")?;
        let x = vector.get_slot(vector3d_slots::X).as_f64();
        let y = vector.get_slot(vector3d_slots::Y).as_f64();
        let z = vector.get_slot(vector3d_slots::Z).as_f64();
        let (px, py) = dobj
            .mapping_to_stage()
            .map(|f| f.project_unguarded(x, y, z))
            .unwrap_or((x, y));
        // Flash Player works in quarter pixels here.
        let quarter = |v: f64| (v * 4.0).round() / 4.0;
        return activation
            .avm2()
            .classes()
            .point
            .construct(activation, &[quarter(px).into(), quarter(py).into()]);
    }
    Ok(Value::Undefined)
}

/// `DisplayObject.globalToLocal3D`: the point of this object's plane that shows at a point of the stage.
pub fn global_to_local_3d<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let point = args.get_object(activation, 0, "point")?;
        let x = point.get_slot(point_slots::X).as_f64();
        let y = point.get_slot(point_slots::Y).as_f64();
        let (lx, ly) = dobj
            .mapping_to_stage()
            .and_then(|f| f.unproject_plane(x, y))
            .unwrap_or((x, y));
        // ... and in twips here
        let twip = |v: f64| (v * 20.0).round() / 20.0;
        return activation
            .avm2()
            .classes()
            .vector3d
            .construct(activation, &[twip(lx).into(), twip(ly).into(), 0.0.into()]);
    }
    Ok(Value::Undefined)
}

pub fn get_bounds<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let target = args
            .try_get_object(0)
            .and_then(|o| o.as_display_object())
            .unwrap_or(dobj);

        let out_bounds = get_dobj_bounds(dobj, target, BoundsMode::Script);

        return new_rectangle(activation, out_bounds);
    }
    Ok(Value::Undefined)
}

pub fn get_rect<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let target = args
            .try_get_object(0)
            .and_then(|o| o.as_display_object())
            .unwrap_or(dobj);

        let out_bounds = get_dobj_bounds(dobj, target, BoundsMode::ScriptWithoutStrokes);

        return new_rectangle(activation, out_bounds);
    }
    Ok(Value::Undefined)
}

pub fn get_mask<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(this) = this.as_display_object() {
        let masker = this
            .masker()
            .map(|m| m.object2_or_null())
            .unwrap_or(Value::Null);

        return Ok(masker);
    }
    Ok(Value::Undefined)
}

pub fn set_mask<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(this) = this.as_display_object() {
        let mask = args.try_get_object(0).and_then(|o| o.as_display_object());
        this.set_mask(mask, activation.gc());
    }
    Ok(Value::Undefined)
}

pub fn get_cache_as_bitmap<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(this) = this.as_display_object() {
        return Ok(this.is_bitmap_cached().into());
    }
    Ok(Value::Undefined)
}

pub fn set_cache_as_bitmap<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(this) = this.as_display_object() {
        let cache = args.get_bool(0);
        this.set_bitmap_cached_preference(cache);
    }
    Ok(Value::Undefined)
}

/// `opaqueBackground`'s getter.
pub fn get_opaque_background<'gc>(
    _activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    _args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(color) = this
        .as_display_object()
        .and_then(|this| this.opaque_background())
    {
        return Ok(color.to_rgb().into());
    }

    Ok(Value::Null)
}

/// `opaqueBackground`'s setter.
pub fn set_opaque_background<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let value = args.get_value(0);
        let color = match value {
            Value::Undefined => unreachable!("Object parameter is never Undefined"),
            Value::Null => None,
            value => Some(Color::from_rgb(value.coerce_to_u32(activation)?, 255)),
        };
        dobj.set_opaque_background(color);
    }

    Ok(Value::Undefined)
}

pub fn set_blend_shader<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Value<'gc>,
    args: FunctionArgs<'_, 'gc>,
) -> Result<Value<'gc>, Error<'gc>> {
    let this = this.as_object().unwrap();

    if let Some(dobj) = this.as_display_object() {
        let Some(shader_data) = args
            .get_object(activation, 0, "shader")?
            .get_slot(shader_slots::_DATA)
            .as_object()
        else {
            return Err(make_error_2007(activation, "data"));
        };

        let shader_handle = shader_data
            .as_shader_data()
            .expect("Shader.data is not a ShaderData instance")
            .pixel_bender_shader()
            .expect("Missing compiled PixelBender shader");

        dobj.set_blend_shader(Some(shader_handle));
    }
    Ok(Value::Undefined)
}
