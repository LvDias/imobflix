use shared_kernel::UseCaseError;

use super::text_enum;

text_enum!(OpeningSource {
    Typed = "typed",
    Carried = "carried",
    Zero = "zero",
});
