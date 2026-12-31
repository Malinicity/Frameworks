use super::*;
use gas_core::world::EntitySetup;

fn world() -> Option<World> {
    let table = TagTable::build(&TagDeclarations::default()).ok()?;
    World::new(WorldConfig {
        limits: Limits {
            entities: 2,
            ..Limits::default()
        },
        table,
        random: Box::new(Still),
    })
    .ok()
}

/// Every test starts and ends with nothing installed, even when it fails.
struct Scope;

impl Scope {
    fn new() -> Self {
        shutdown();
        Self
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        shutdown();
    }
}

fn put() -> Result<Rc<Library>, InstallError> {
    let (Some(world), library) = (world(), Library::default()) else {
        return Err(InstallError::Busy);
    };
    install(world, library)?;
    library_now()
}

fn library_now() -> Result<Rc<Library>, InstallError> {
    library().ok_or(InstallError::Busy)
}

/// Work asked for while the world is out waits for it, once and in order.
#[test]
fn work_asked_while_the_world_is_busy_waits_for_it() {
    let _scope = Scope::new();
    assert!(put().is_ok());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (first, second) = (Rc::clone(&seen), Rc::clone(&seen));
    let outer = with_world(|_| {
        with_world_or_later(move |_| first.borrow_mut().push(1));
        with_world_or_later(move |_| second.borrow_mut().push(2));
        seen.borrow().len()
    });
    assert_eq!(outer.ok(), Some(0));
    assert_eq!(*seen.borrow(), [1, 2]);
    // With the world free it runs at once.
    let now = Rc::clone(&seen);
    with_world_or_later(move |_| now.borrow_mut().push(3));
    assert_eq!(*seen.borrow(), [1, 2, 3]);
}

#[test]
fn a_second_install_is_refused_and_changes_nothing() -> Result<(), InstallError> {
    let _scope = Scope::new();
    let first = put()?;
    assert_eq!(put().err(), Some(InstallError::AlreadyInstalled));
    assert!(Rc::ptr_eq(&first, &library_now()?));
    let spawned = with_world(|world| world.spawn(&EntitySetup::default()));
    let Ok(Ok(id)) = spawned else {
        return Err(InstallError::Busy);
    };
    assert_eq!(put().err(), Some(InstallError::AlreadyInstalled));
    assert_eq!(with_world(|world| world.contains(id)), Ok(true));
    Ok(())
}

#[test]
fn nothing_is_installed_from_inside_the_work() -> Result<(), InstallError> {
    let _scope = Scope::new();
    let first = put()?;
    let inside = with_world(|_| put().err());
    assert_eq!(inside, Ok(Some(InstallError::AlreadyInstalled)));
    // The world that was out came back to the same library.
    assert!(Rc::ptr_eq(&first, &library_now()?));
    assert!(with_world(|_| ()).is_ok());
    Ok(())
}

#[test]
fn a_shutdown_under_the_work_leaves_nothing_and_blocks_an_install_until_it_ends()
-> Result<(), InstallError> {
    let _scope = Scope::new();
    put()?;
    let inside = with_world(|_| {
        shutdown();
        put().err()
    });
    assert_eq!(inside, Ok(Some(InstallError::Busy)));
    // Neither the old world nor a stand-in is kept.
    assert!(library().is_none());
    assert_eq!(with_world(|_| ()), Err(WorldUnavailable::NotInstalled));
    // Once the work has ended a clean install is allowed again.
    let second = put()?;
    assert!(Rc::ptr_eq(&second, &library_now()?));
    Ok(())
}

#[test]
fn a_clean_install_knows_nothing_of_the_one_before() -> Result<(), InstallError> {
    let _scope = Scope::new();
    put()?;
    let spawned = with_world(|world| world.spawn(&EntitySetup::default()));
    let Ok(Ok(old)) = spawned else {
        return Err(InstallError::Busy);
    };
    let ran = Rc::new(RefCell::new(0));
    let count = Rc::clone(&ran);
    let held = with_world(|_| {
        with_world_or_later(move |_| *count.borrow_mut() += 1);
        retire(old);
        shutdown();
    });
    assert_eq!(held, Ok(()));
    put()?;
    // The cleanup asked of the first world is gone with it, and so are its handles.
    assert_eq!(with_world(|world| world.contains(old)), Ok(false));
    assert_eq!(*ran.borrow(), 0);
    Ok(())
}

#[test]
fn a_lent_world_comes_back_to_the_same_library_and_a_shutdown_while_lent_leaves_none()
-> Result<(), InstallError> {
    let _scope = Scope::new();
    let first = put()?;
    let lent = with_world(|world| {
        lend(world, || {
            assert_eq!(put().err(), Some(InstallError::AlreadyInstalled))
        })
    });
    assert_eq!(lent, Ok(Ok(())));
    assert!(Rc::ptr_eq(&first, &library_now()?));
    let lent = with_world(|world| lend(world, shutdown));
    assert_eq!(lent, Ok(Err(WorldUnavailable::NotInstalled)));
    assert!(library().is_none());
    assert_eq!(with_world(|_| ()), Err(WorldUnavailable::NotInstalled));
    Ok(())
}
